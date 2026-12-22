//! Local network screen: any browser on the same network can show the hub pages.
//!
//! Off by default. Only addresses of a private network are answered, a code pairs each
//! screen, and actions need a second switch. A screen only asks: the app checks each
//! request, and one tap sends one action, like on the hub itself.

pub mod view;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::sync::watch;

/// Characters that cannot be mistaken for one another.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LEN: usize = 12;
const COOKIE: &str = "sc_hub";
/// Wrong codes accepted before a pause.
const MAX_FAILS: u32 = 8;
const FAIL_PAUSE: Duration = Duration::from_secs(30);

/// What a paired screen asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    /// `held`: the key was kept pressed, asked for the dangerous actions.
    Action {
        id: String,
        #[serde(default)]
        held: bool,
    },
    Toggle { list: usize, step: usize },
    Start { list: usize },
    /// The screen keeps this page (its id), or follows the situation again (0).
    Page { screen: String, page: u32 },
}

/// Kind of device, as the browser describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Phone,
    Tablet,
    Computer,
}

/// A connected screen: the id its browser keeps (None while it only checks its pairing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub screen: Option<String>,
    pub device: Device,
}

impl Seen {
    fn from_query(q: &str) -> Self {
        let get = |k: &str| q.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v);
        let device = match get("device") {
            Some("phone") => Device::Phone,
            Some("tablet") => Device::Tablet,
            _ => Device::Computer,
        };
        Self { screen: get("screen").filter(|s| valid_screen(s)).map(str::to_owned), device }
    }
}

/// 16 hexadecimal digits.
pub fn valid_screen(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    /// Empty while the server is off: everything is refused.
    code: RwLock<String>,
    view: watch::Sender<Arc<str>>,
    commands: Mutex<Sender<Command>>,
    /// One entry per open stream.
    clients: Mutex<Vec<Seen>>,
    fails: Mutex<(u32, Option<Instant>)>,
    wake: Wake,
}

impl Shared {
    fn is_code(&self, given: &str) -> bool {
        let code = self.code.read().unwrap_or_else(PoisonError::into_inner);
        !code.is_empty() && same(code.as_bytes(), given.as_bytes())
    }

    fn paired(&self, headers: &HeaderMap) -> bool {
        let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
        cookies.filter_map(|c| c.trim().split_once('=')).any(|(k, v)| k == COOKIE && self.is_code(v))
    }
}

/// Comparison whose duration does not tell how much is right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn new_code() -> anyhow::Result<String> {
    let mut b = [0u8; CODE_LEN];
    getrandom::getrandom(&mut b).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(b.iter().map(|x| ALPHABET[usize::from(x % 32)] as char).collect())
}

pub fn valid_code(c: &str) -> bool {
    c.len() == CODE_LEN && c.bytes().all(|b| ALPHABET.contains(&b))
}

/// "ABCD-EFGH-JKLM", easier to type.
pub fn pretty_code(c: &str) -> String {
    c.as_bytes().chunks(4).map(|p| String::from_utf8_lossy(p).into_owned()).collect::<Vec<_>>().join("-")
}

fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => v.to_ipv4_mapped().is_some_and(|v| is_local(IpAddr::V4(v))),
    }
}

/// Addresses other devices can use, the one of the main network first.
pub fn addresses() -> Vec<Ipv4Addr> {
    // Asks the system which address it would use; nothing is sent.
    let main = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").and_then(|()| s.local_addr()))
        .ok()
        .map(|a| a.ip());
    let mut list: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(v) if v.is_private() => Some(v),
            _ => None,
        })
        .collect();
    list.sort_by_key(|v| (main != Some(IpAddr::V4(*v)), *v));
    list.dedup();
    list
}

pub struct Remote {
    shared: Arc<Shared>,
    commands: Receiver<Command>,
    task: Option<tokio::task::JoinHandle<()>>,
    addr: Option<SocketAddr>,
    pub error: Option<String>,
}

impl Remote {
    pub fn new(wake: Wake) -> Self {
        let (tx, commands) = channel();
        let shared = Shared {
            code: Default::default(),
            view: watch::channel(Arc::from("")).0,
            commands: Mutex::new(tx),
            clients: Default::default(),
            fails: Default::default(),
            wake,
        };
        Self { shared: Arc::new(shared), commands, task: None, addr: None, error: None }
    }

    pub fn running(&self) -> bool {
        self.task.is_some()
    }

    pub fn port(&self) -> Option<u16> {
        self.addr.map(|a| a.port())
    }

    /// Connected screens, each one once.
    pub fn screens(&self) -> Vec<Seen> {
        let mut out: Vec<Seen> = Vec::new();
        for c in self.shared.clients.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            if c.screen.is_some() && !out.iter().any(|o| o.screen == c.screen) {
                out.push(c.clone());
            }
        }
        out
    }

    /// Someone is waiting for a view.
    pub fn watched(&self) -> bool {
        !self.shared.clients.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    /// Changing the code disconnects every screen.
    pub fn set_code(&self, code: &str) {
        let mut c = self.shared.code.write().unwrap_or_else(PoisonError::into_inner);
        if *c != code {
            *c = code.to_string();
        }
    }

    pub fn start(&mut self, rt: &tokio::runtime::Handle, port: u16, code: &str) {
        self.stop();
        self.error = None;
        let bound = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).and_then(|l| {
            l.set_nonblocking(true)?;
            Ok((l.local_addr()?, l))
        });
        let (addr, listener) = match bound {
            Ok(l) => l,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        self.set_code(code);
        self.addr = Some(addr);
        let app = router(self.shared.clone()).into_make_service_with_connect_info::<SocketAddr>();
        self.task = Some(rt.spawn(async move {
            let served = match tokio::net::TcpListener::from_std(listener) {
                Ok(l) => axum::serve(l, app).await,
                Err(e) => Err(e),
            };
            if let Err(e) = served {
                tracing::warn!("local screen server: {e}");
            }
        }));
    }

    pub fn stop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
        self.addr = None;
        // Connections still open are refused from now on.
        self.set_code("");
        while self.commands.try_recv().is_ok() {}
    }

    pub fn publish(&self, view: String) {
        self.shared.view.send_replace(Arc::from(view));
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop();
    }
}

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/", get(|| file("text/html; charset=utf-8", include_bytes!("index.html"))))
        .route("/app.js", get(|| file("text/javascript; charset=utf-8", include_bytes!("app.js"))))
        .route("/style.css", get(|| file("text/css; charset=utf-8", include_bytes!("style.css"))))
        .route("/font/:name", get(font))
        .route("/api/pair", post(pair))
        .route("/api/events", get(events))
        .route("/api/command", post(command))
        .layer(DefaultBodyLimit::max(2048))
        .layer(middleware::from_fn(guard))
        .with_state(shared)
}

async fn file(kind: &'static str, body: &'static [u8]) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, kind)], body)
}

async fn font(Path(name): Path<String>) -> Response {
    let body: &'static [u8] = match name.as_str() {
        "display" => include_bytes!("../../assets/fonts/Orbitron.ttf"),
        "bold" => include_bytes!("../../assets/fonts/Rajdhani-Bold.ttf"),
        "body" => include_bytes!("../../assets/fonts/Rajdhani-SemiBold.ttf"),
        "mono" => include_bytes!("../../assets/fonts/ShareTechMono.ttf"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    file("font/ttf", body).await.into_response()
}

/// Private network only, reached by its address (a public name pointing here is refused),
/// and requests that change something must come from our own page.
async fn guard(ConnectInfo(peer): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default().to_string();
    let by_address = host.parse::<SocketAddr>().map(|a| a.ip()).or_else(|_| host.parse::<IpAddr>()).is_ok_and(is_local)
        || host.split(':').next() == Some("localhost");
    let ours = req.method().is_safe()
        || (req.headers().contains_key("x-sc-hub")
            && req.headers().get(header::ORIGIN).is_none_or(|o| o.as_bytes() == format!("http://{host}").as_bytes()));
    if !is_local(peer.ip()) || !by_address || !ours {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let csp = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; \
               connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
    for (k, v) in [
        (header::CONTENT_SECURITY_POLICY, csp),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    res
}

#[derive(Deserialize)]
struct Pair {
    code: String,
}

async fn pair(State(s): State<Arc<Shared>>, Json(p): Json<Pair>) -> Response {
    let mut fails = s.fails.lock().unwrap_or_else(PoisonError::into_inner);
    if fails.1.is_some_and(|until| Instant::now() < until) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let code: String = p.code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase();
    if !s.is_code(&code) {
        fails.0 += 1;
        if fails.0 >= MAX_FAILS {
            *fails = (0, Some(Instant::now() + FAIL_PAUSE));
        }
        return StatusCode::UNAUTHORIZED.into_response();
    }
    *fails = (0, None);
    let cookie = format!("{COOKIE}={code}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict");
    ([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response()
}

/// Lists a screen for as long as its stream lives.
struct Client(Arc<Shared>, Seen);

impl Client {
    fn new(s: Arc<Shared>, seen: Seen) -> Self {
        s.clients.lock().unwrap_or_else(PoisonError::into_inner).push(seen.clone());
        (s.wake)();
        Self(s, seen)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let mut list = self.0.clients.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = list.iter().position(|c| *c == self.1) {
            list.remove(i);
        }
        drop(list);
        (self.0.wake)();
    }
}

async fn events(State(s): State<Arc<Shared>>, uri: Uri, headers: HeaderMap) -> Response {
    if !s.paired(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut rx = s.view.subscribe();
    // The current view goes out at once.
    rx.mark_changed();
    let stream = futures_util::stream::unfold((rx, Client::new(s, Seen::from_query(uri.query().unwrap_or_default())), headers), |(mut rx, client, headers)| async move {
        loop {
            let news = tokio::time::timeout(Duration::from_secs(1), rx.changed()).await;
            if !client.0.paired(&headers) || matches!(news, Ok(Err(_))) {
                return None;
            }
            if news.is_ok() {
                let view = rx.borrow_and_update().clone();
                let event = Event::default().data(&*view);
                return Some((Ok::<_, std::convert::Infallible>(event), (rx, client, headers)));
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

async fn command(State(s): State<Arc<Shared>>, headers: HeaderMap, Json(c): Json<Command>) -> StatusCode {
    if !s.paired(&headers) {
        return StatusCode::UNAUTHORIZED;
    }
    let sent = s.commands.lock().unwrap_or_else(PoisonError::into_inner).send(c);
    (s.wake)();
    if sent.is_ok() { StatusCode::ACCEPTED } else { StatusCode::SERVICE_UNAVAILABLE }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn ask(port: u16, method: &str, path: &str, headers: &str, body: &str) -> String {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let host = if headers.to_lowercase().contains("host:") { String::new() } else { format!("Host: 127.0.0.1:{port}\r\n") };
        let req = format!(
            "{method} {path} HTTP/1.1\r\n{host}{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        // The event stream never ends: read what comes at first.
        let _ = tokio::time::timeout(Duration::from_millis(400), s.read_to_end(&mut out)).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    fn status(r: &str) -> u16 {
        r.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    #[test]
    fn codes() {
        let c = new_code().unwrap();
        assert!(valid_code(&c));
        assert_ne!(c, new_code().unwrap());
        assert_eq!(pretty_code("ABCDEFGHJKLM"), "ABCD-EFGH-JKLM");
        assert!(!valid_code("") && !valid_code("abcdefghjklm"));
    }

    #[test]
    fn screens_are_recognized() {
        let seen = Seen::from_query("screen=0123456789abcdef&device=tablet");
        assert_eq!(seen, Seen { screen: Some("0123456789abcdef".into()), device: Device::Tablet });
        for bad in ["", "screen=", "screen=0123456789ABCDEF", "screen=../../etc/passwd1", "screen=%3Cscript%3E12345"] {
            assert_eq!(Seen::from_query(bad), Seen { screen: None, device: Device::Computer }, "{bad}");
        }
        let c = serde_json::from_str::<Command>(r#"{"do":"page","screen":"0123456789abcdef","page":2}"#).unwrap();
        assert_eq!(c, Command::Page { screen: "0123456789abcdef".into(), page: 2 });
    }

    #[test]
    fn only_private_addresses() {
        for ok in ["192.168.1.4", "10.0.0.2", "172.20.0.1", "127.0.0.1", "::ffff:192.168.1.4"] {
            assert!(is_local(ok.parse().unwrap()), "{ok}");
        }
        for no in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "2001:db8::1"] {
            assert!(!is_local(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn a_screen_must_pair_and_is_cut_off_when_the_code_changes() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut r = Remote::new(Arc::new(|| {}));
        r.start(rt.handle(), 0, "ABCDEFGHJKLM");
        let port = r.port().unwrap();
        r.publish("{\"n\":1}".into());
        let hub = "X-Sc-Hub: 1\r\n";
        let ck = "Cookie: sc_hub=ABCDEFGHJKLM\r\n";
        rt.block_on(async {
            assert_eq!(status(&ask(port, "GET", "/", "", "").await), 200);
            assert_eq!(status(&ask(port, "GET", "/font/mono", "", "").await), 200);
            // Another site, or a public name pointing at this computer.
            assert_eq!(status(&ask(port, "GET", "/", "Host: evil.example\r\n", "").await), 403);
            assert_eq!(status(&ask(port, "POST", "/api/pair", "", "{\"code\":\"ABCDEFGHJKLM\"}").await), 403);
            let other = format!("{hub}Origin: http://evil.example\r\n");
            assert_eq!(status(&ask(port, "POST", "/api/pair", &other, "{\"code\":\"ABCDEFGHJKLM\"}").await), 403);

            assert_eq!(status(&ask(port, "GET", "/api/events", "", "").await), 401);
            let act = "{\"do\":\"action\",\"id\":\"v_lights\"}";
            assert_eq!(status(&ask(port, "POST", "/api/command", hub, act).await), 401);
            assert_eq!(status(&ask(port, "POST", "/api/pair", hub, "{\"code\":\"WRONG\"}").await), 401);
            let ok = ask(port, "POST", "/api/pair", hub, "{\"code\":\"abcd-efgh-jklm\"}").await;
            assert_eq!(status(&ok), 204);
            assert!(ok.contains("sc_hub=ABCDEFGHJKLM") && ok.contains("HttpOnly"));

            assert!(ask(port, "GET", "/api/events", ck, "").await.contains("data: {\"n\":1}"));
            assert_eq!(status(&ask(port, "POST", "/api/command", &format!("{hub}{ck}"), act).await), 202);
        });
        assert_eq!(r.commands(), [Command::Action { id: "v_lights".into(), held: false }]);
        r.set_code("MMMMMMMMMMMM");
        rt.block_on(async {
            assert_eq!(status(&ask(port, "GET", "/api/events", ck, "").await), 401);
            for _ in 0..MAX_FAILS {
                assert_eq!(status(&ask(port, "POST", "/api/pair", hub, "{\"code\":\"WRONG\"}").await), 401);
            }
            assert_eq!(status(&ask(port, "POST", "/api/pair", hub, "{\"code\":\"MMMMMMMMMMMM\"}").await), 429);
        });
        r.stop();
        assert!(!r.running());
    }
}
