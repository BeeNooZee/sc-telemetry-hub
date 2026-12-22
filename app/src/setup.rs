//! First launch assistant: finds out what keeps the telemetry from arriving.
//! It only looks (process list, local port, connection status); no file of the game is touched.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use sc_client::{ClientConfig, ConnectionStatus};

/// Pause between two looks while the assistant is open.
const EVERY: Duration = Duration::from_secs(3);

/// What the computer tells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probe {
    /// The game is running. None: unknown on this system.
    pub game: Option<bool>,
    /// Something answers at the address of the telemetry.
    pub port: bool,
}

/// The first thing to fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocker {
    /// The address is not the one of the game.
    Address,
    GameClosed,
    /// The game runs but its telemetry does not answer.
    ServiceClosed,
    /// Nothing answers, and this system cannot tell if the game runs.
    NothingAnswers,
    PassphraseMissing,
    PassphraseRefused,
    TooManyTries,
    NotConnected,
    /// Connected, but no data comes, or another error (technical text).
    Other(String),
    /// Still looking.
    Waiting,
}

/// Host and port of "http://host:port".
fn target(endpoint: &str) -> Option<String> {
    let rest = endpoint.trim().strip_prefix("http://")?.trim_end_matches('/');
    let (host, port) = rest.rsplit_once(':')?;
    (!host.is_empty() && port.parse::<u16>().is_ok()).then(|| rest.to_string())
}

/// None once telemetry arrives.
pub fn blocker(cfg: &ClientConfig, status: &ConnectionStatus, receiving: bool, probe: Option<Probe>) -> Option<Blocker> {
    use ConnectionStatus as S;
    if *status == S::Connected && receiving {
        return None;
    }
    if target(&cfg.endpoint).is_none() {
        return Some(Blocker::Address);
    }
    let Some(p) = probe else { return Some(Blocker::Waiting) };
    Some(if !p.port {
        match p.game {
            _ if cfg.endpoint.trim().trim_end_matches('/') != sc_proto::DEFAULT_ENDPOINT => Blocker::Address,
            Some(false) => Blocker::GameClosed,
            Some(true) => Blocker::ServiceClosed,
            None => Blocker::NothingAnswers,
        }
    } else if cfg.passphrase.is_empty() {
        Blocker::PassphraseMissing
    } else {
        match status {
            S::AuthFailed(_) => Blocker::PassphraseRefused,
            S::RateLimited(_) => Blocker::TooManyTries,
            S::Disconnected => Blocker::NotConnected,
            S::Error(e) => Blocker::Other(e.clone()),
            // The port just opened: the next try of the client will tell.
            S::Connecting | S::Connected | S::Unavailable(_) => Blocker::Waiting,
        }
    })
}

/// Looks for the game in the process list.
#[cfg(windows)]
fn game_running() -> Option<bool> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq StarCitizen.exe", "/FO", "CSV", "/NH"])
        .creation_flags(NO_WINDOW)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).to_lowercase().contains("starcitizen.exe"))
}

/// The game only exists on Windows.
#[cfg(not(windows))]
fn game_running() -> Option<bool> {
    None
}

fn answers(endpoint: &str) -> bool {
    let addrs: Vec<SocketAddr> =
        target(endpoint).and_then(|t| t.to_socket_addrs().ok()).map(Iterator::collect).unwrap_or_default();
    addrs.iter().any(|a| TcpStream::connect_timeout(a, Duration::from_millis(800)).is_ok())
}

pub fn look(endpoint: &str) -> Probe {
    Probe { game: game_running(), port: answers(endpoint) }
}

/// Repeated looks, in the background.
#[derive(Default)]
pub struct Prober {
    pub last: Option<Probe>,
    endpoint: String,
    rx: Option<Receiver<Probe>>,
    at: Option<Instant>,
}

impl Prober {
    pub fn tick(&mut self, ctx: &egui::Context, endpoint: &str, now: Instant) {
        if self.endpoint != endpoint {
            *self = Self { endpoint: endpoint.to_string(), ..Default::default() };
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(p) => self.last = Some(p),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => {}
            }
            self.rx = None;
        }
        if self.at.is_some_and(|t| now.saturating_duration_since(t) < EVERY) {
            return;
        }
        self.at = Some(now);
        let (tx, rx) = channel();
        let (ctx, endpoint) = (ctx.clone(), endpoint.to_string());
        std::thread::spawn(move || {
            let _ = tx.send(look(&endpoint));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(endpoint: &str, passphrase: &str) -> ClientConfig {
        ClientConfig { endpoint: endpoint.into(), passphrase: passphrase.into() }
    }

    #[test]
    fn names_the_first_thing_to_fix() {
        use ConnectionStatus as S;
        let ok = cfg(sc_proto::DEFAULT_ENDPOINT, "p");
        let empty = cfg(sc_proto::DEFAULT_ENDPOINT, "");
        let probe = |game, port| Some(Probe { game, port });
        let gone = S::Unavailable("refused".into());
        let refused = S::AuthFailed("no".into());
        let open = probe(Some(true), true);
        for (c, s, receiving, p, want) in [
            (&ok, &S::Connected, true, None, None),
            (&ok, &S::Connected, false, open, Some(Blocker::Waiting)),
            (&ok, &gone, false, None, Some(Blocker::Waiting)),
            (&ok, &gone, false, probe(Some(false), false), Some(Blocker::GameClosed)),
            (&ok, &gone, false, probe(Some(true), false), Some(Blocker::ServiceClosed)),
            (&ok, &gone, false, probe(None, false), Some(Blocker::NothingAnswers)),
            // Without a passphrase the client says "refused" even when the game is closed.
            (&empty, &refused, false, probe(Some(false), false), Some(Blocker::GameClosed)),
            (&empty, &refused, false, open, Some(Blocker::PassphraseMissing)),
            (&ok, &refused, false, open, Some(Blocker::PassphraseRefused)),
            (&ok, &S::RateLimited(String::new()), false, open, Some(Blocker::TooManyTries)),
            (&ok, &S::Disconnected, false, open, Some(Blocker::NotConnected)),
            (&ok, &S::Error("x".into()), false, open, Some(Blocker::Other("x".into()))),
            (&cfg("127.0.0.1", "p"), &gone, false, open, Some(Blocker::Address)),
            (&cfg("http://127.0.0.1:1", "p"), &gone, false, probe(Some(true), false), Some(Blocker::Address)),
        ] {
            assert_eq!(blocker(c, s, receiving, p), want, "{c:?} {s:?} {p:?}");
        }
    }

    #[test]
    fn sees_an_open_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        assert!(answers(&url));
        drop(l);
        assert!(!answers(&url));
        assert!(!answers("nonsense"));
    }
}
