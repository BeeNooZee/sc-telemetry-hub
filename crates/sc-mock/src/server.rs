//! gRPC server implementing `sc.game.telemetry.v1.GameTelemetryService` on top of the
//! [`Simulator`], with the same authentication rules as the real game.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sc_proto::game_telemetry_service_server::{GameTelemetryService, GameTelemetryServiceServer};
use sc_proto::{
    ListTriggerableActionsRequest, ListTriggerableActionsResponse, TelemetryStreamRequest,
    TelemetryStreamResponse, TriggerGameActionRequest, TriggerGameActionResponse,
    TriggerGameActionStatus,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream, TcpListenerStream};
use tokio_stream::{Stream, StreamExt};
use tonic::{metadata::MetadataMap, Request, Response, Status};
use tracing::{debug, info, warn};

use crate::actions;
use crate::sim::{Scenario, Simulator};

/// Wrong passphrases tolerated within [`AUTH_WINDOW`] before calls are throttled.
pub const AUTH_MAX_FAILURES: usize = 5;
/// Window for counting wrong passphrases, and duration of the throttle.
pub const AUTH_WINDOW: Duration = Duration::from_secs(1);
/// Minimum delay between two triggers of the same action.
pub const ACTION_COOLDOWN: Duration = Duration::from_millis(500);
/// Maximum hold duration accepted by `TriggerGameAction`.
pub const MAX_HOLD: Duration = Duration::from_secs(10);

/// Options of the mock server.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    /// Listen address (default `127.0.0.1:2942`, like the game).
    pub addr: SocketAddr,
    /// Passphrase expected in `authorization: Bearer <passphrase>`.
    pub passphrase: String,
    /// Interval between frames (default 50 ms = 20 Hz).
    pub interval: Duration,
    /// Where the scripted loop starts.
    pub scenario: Scenario,
    /// Whether `GameFrame.debug` is filled.
    pub debug_info: bool,
    /// Whether `TriggerGameAction` is allowed (otherwise every call is FILTERED).
    pub actions_enabled: bool,
    /// Seed for the simulator noise.
    pub seed: u64,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], 2942)),
            passphrase: "dev-passphrase".into(),
            interval: Duration::from_millis(50),
            scenario: Scenario::Tour,
            debug_info: true,
            actions_enabled: true,
            seed: 42,
        }
    }
}

/// Passphrase check with burst throttling, as documented in the proto.
#[derive(Debug)]
struct Auth {
    passphrase: String,
    state: Mutex<AuthState>,
}

#[derive(Debug, Default)]
struct AuthState {
    failures: VecDeque<Instant>,
    locked_until: Option<Instant>,
}

impl Auth {
    #[allow(clippy::result_large_err)] // tonic::Status is what the handlers return anyway
    fn check(&self, md: &MetadataMap) -> Result<(), Status> {
        let now = Instant::now();
        let mut st = self.state.lock().unwrap();
        if st.locked_until.is_some_and(|t| now < t) {
            return Err(Status::resource_exhausted("too many wrong passphrases, retry later"));
        }
        let provided = md
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "));
        if provided == Some(self.passphrase.as_str()) {
            return Ok(());
        }
        while st.failures.front().is_some_and(|&t| now.duration_since(t) > AUTH_WINDOW) {
            st.failures.pop_front();
        }
        st.failures.push_back(now);
        if st.failures.len() >= AUTH_MAX_FAILURES {
            st.failures.clear();
            st.locked_until = Some(now + AUTH_WINDOW);
            warn!("too many wrong passphrases: throttling all calls for {:?}", AUTH_WINDOW);
        }
        Err(match provided {
            None => Status::unauthenticated("missing \"authorization: Bearer <passphrase>\" metadata"),
            Some(_) => Status::unauthenticated("wrong passphrase"),
        })
    }
}

#[derive(Debug, Default)]
struct RateLimit {
    last: HashMap<String, Instant>,
    hold_until: HashMap<String, Instant>,
}

/// The `GameTelemetryService` implementation. Ticks a shared [`Simulator`] in the background and
/// broadcasts every frame to all open streams.
#[derive(Debug)]
pub struct MockService {
    sim: Arc<Mutex<Simulator>>,
    tx: broadcast::Sender<Arc<TelemetryStreamResponse>>,
    auth: Auth,
    actions_enabled: bool,
    rate: Mutex<RateLimit>,
    ticker: JoinHandle<()>,
}

impl Drop for MockService {
    fn drop(&mut self) {
        self.ticker.abort();
    }
}

impl MockService {
    /// Creates the service and starts the frame ticker. Must be called inside a Tokio runtime.
    pub fn new(opts: &ServeOptions) -> Self {
        let sim = Simulator::new(opts.seed).with_scenario(opts.scenario).with_debug_info(opts.debug_info);
        let sim = Arc::new(Mutex::new(sim));
        let (tx, _) = broadcast::channel(64);
        let ticker = {
            let sim = sim.clone();
            let tx = tx.clone();
            let interval = opts.interval.max(Duration::from_millis(1));
            tokio::spawn(async move {
                let start = Instant::now();
                let mut tick = tokio::time::interval(interval);
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    tick.tick().await;
                    let frame = sim.lock().unwrap().frame(start.elapsed());
                    if let Some(ev) = &frame.events {
                        debug!(seq = frame.header.map(|h| h.sequence), events = ?ev.events, "game events");
                    }
                    // Err only means no subscriber: the game keeps running anyway.
                    let _ = tx.send(Arc::new(frame));
                }
            })
        };
        Self {
            sim,
            tx,
            auth: Auth { passphrase: opts.passphrase.clone(), state: Mutex::default() },
            actions_enabled: opts.actions_enabled,
            rate: Mutex::default(),
            ticker,
        }
    }

    /// Shared simulator, e.g. to inspect or drive it from tests.
    pub fn simulator(&self) -> Arc<Mutex<Simulator>> {
        self.sim.clone()
    }

    /// Wraps the service in the tonic server type.
    pub fn into_server(self) -> GameTelemetryServiceServer<Self> {
        GameTelemetryServiceServer::new(self)
    }
}

/// Logs when a stream is dropped (client disconnected).
struct StreamGuard {
    peer: String,
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        info!(peer = %self.peer, "telemetry stream closed");
    }
}

type FrameStream = Pin<Box<dyn Stream<Item = Result<TelemetryStreamResponse, Status>> + Send + 'static>>;

fn peer(addr: Option<SocketAddr>) -> String {
    addr.map(|a| a.to_string()).unwrap_or_else(|| "unknown".into())
}

#[tonic::async_trait]
impl GameTelemetryService for MockService {
    type TelemetryStreamStream = FrameStream;

    async fn telemetry_stream(
        &self,
        request: Request<TelemetryStreamRequest>,
    ) -> Result<Response<Self::TelemetryStreamStream>, Status> {
        let peer = peer(request.remote_addr());
        if let Err(e) = self.auth.check(request.metadata()) {
            warn!(%peer, code = ?e.code(), "telemetry stream rejected");
            return Err(e);
        }
        info!(%peer, "telemetry stream opened");
        let guard = StreamGuard { peer };
        // Contract details are sent once per revision to each client, like the game.
        let mut sent_revision: Option<u32> = None;
        let stream = BroadcastStream::new(self.tx.subscribe()).filter_map(move |item| {
            let _keep = &guard;
            match item {
                Ok(frame) => {
                    let mut frame = (*frame).clone();
                    if let Some(c) = frame.actor.as_mut().and_then(|a| a.state.as_mut()).and_then(|s| s.tracked_contract.as_mut()) {
                        if sent_revision == Some(c.revision) {
                            c.details = None;
                        } else {
                            sent_revision = Some(c.revision);
                        }
                    }
                    Some(Ok(frame))
                }
                Err(BroadcastStreamRecvError::Lagged(n)) => {
                    debug!(skipped = n, "slow client skipped frames");
                    None
                }
            }
        });
        Ok(Response::new(Box::pin(stream)))
    }

    async fn trigger_game_action(
        &self,
        request: Request<TriggerGameActionRequest>,
    ) -> Result<Response<TriggerGameActionResponse>, Status> {
        let peer = peer(request.remote_addr());
        self.auth.check(request.metadata())?;
        let req = request.into_inner();
        let hold_ms = req.hold_ms.filter(|&h| h > 0).map(|h| h.min(MAX_HOLD.as_millis() as u32));
        let (status, message) = self.trigger(&req.action_name, hold_ms);
        info!(%peer, action = %req.action_name, ?hold_ms, ?status, %message, "trigger game action");
        Ok(Response::new(TriggerGameActionResponse { status: status as i32, message }))
    }

    async fn list_triggerable_actions(
        &self,
        request: Request<ListTriggerableActionsRequest>,
    ) -> Result<Response<ListTriggerableActionsResponse>, Status> {
        self.auth.check(request.metadata())?;
        debug!(peer = %peer(request.remote_addr()), "list triggerable actions");
        Ok(Response::new(ListTriggerableActionsResponse { actions: actions::triggerable_actions() }))
    }
}

impl MockService {
    fn trigger(&self, name: &str, hold_ms: Option<u32>) -> (TriggerGameActionStatus, String) {
        use TriggerGameActionStatus as S;
        if !self.actions_enabled {
            return (S::Filtered, "game actions are disabled in the game settings".into());
        }
        let Some(def) = actions::find(name) else {
            return (S::UnknownAction, format!("unknown action \"{name}\""));
        };
        if hold_ms.is_some() && !def.holdable {
            return (S::HoldNotAllowed, format!("{name} is not holdable"));
        }
        let now = Instant::now();
        {
            let rate = self.rate.lock().unwrap();
            if rate.hold_until.get(name).is_some_and(|&t| now < t) {
                return (S::RateLimited, "a hold of this action is still pending".into());
            }
            if rate.last.get(name).is_some_and(|&t| now.duration_since(t) < ACTION_COOLDOWN) {
                return (S::RateLimited, "triggered too recently".into());
            }
        }
        let outcome = self.sim.lock().unwrap().apply_action(name, hold_ms);
        if outcome.status == S::Ok {
            let mut rate = self.rate.lock().unwrap();
            rate.last.insert(name.to_string(), now);
            if let Some(h) = hold_ms {
                rate.hold_until.insert(name.to_string(), now + Duration::from_millis(h as u64));
            }
        }
        (outcome.status, outcome.message)
    }
}

/// Runs the mock server until Ctrl-C.
pub async fn serve(opts: ServeOptions) -> anyhow::Result<()> {
    serve_with_shutdown(opts, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}

/// Runs the mock server on `opts.addr` until `shutdown` completes.
pub async fn serve_with_shutdown(opts: ServeOptions, shutdown: impl Future<Output = ()> + Send) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(opts.addr).await?;
    serve_with_listener(opts, listener, shutdown).await
}

/// Runs the mock server on an already bound listener (e.g. `127.0.0.1:0` in tests) until
/// `shutdown` completes. `opts.addr` is ignored.
pub async fn serve_with_listener(
    opts: ServeOptions,
    listener: tokio::net::TcpListener,
    shutdown: impl Future<Output = ()> + Send,
) -> anyhow::Result<()> {
    let local = listener.local_addr()?;
    info!(
        addr = %local,
        interval_ms = opts.interval.as_millis() as u64,
        scenario = ?opts.scenario,
        debug_info = opts.debug_info,
        actions_enabled = opts.actions_enabled,
        "sc-mock telemetry server listening (authorization: Bearer <passphrase>)"
    );
    let svc = MockService::new(&opts).into_server();
    tonic::transport::Server::builder()
        .add_service(svc)
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
        .await?;
    info!("sc-mock stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_proto::game_telemetry_service_client::GameTelemetryServiceClient;
    use tonic::metadata::MetadataValue;

    fn authed<T>(msg: T, pass: &str) -> Request<T> {
        let mut r = Request::new(msg);
        r.metadata_mut().insert("authorization", MetadataValue::try_from(format!("Bearer {pass}")).unwrap());
        r
    }

    #[tokio::test]
    async fn end_to_end_auth_stream_and_actions() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let opts = ServeOptions { interval: Duration::from_millis(10), scenario: Scenario::Flight, ..Default::default() };
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(serve_with_listener(opts, listener, async {
            let _ = stop_rx.await;
        }));
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut client = GameTelemetryServiceClient::connect(format!("http://{addr}")).await.unwrap();

        // missing / wrong passphrase
        let e = client.list_triggerable_actions(ListTriggerableActionsRequest {}).await.unwrap_err();
        assert_eq!(e.code(), tonic::Code::Unauthenticated);
        let e = client.list_triggerable_actions(authed(ListTriggerableActionsRequest {}, "nope")).await.unwrap_err();
        assert_eq!(e.code(), tonic::Code::Unauthenticated);

        // right passphrase
        let list = client
            .list_triggerable_actions(authed(ListTriggerableActionsRequest {}, "dev-passphrase"))
            .await
            .unwrap()
            .into_inner();
        assert!(list.actions.iter().any(|a| a.action_name == "v_invoke_ping" && a.holdable));

        // stream frames
        let mut stream = client
            .telemetry_stream(authed(TelemetryStreamRequest {}, "dev-passphrase"))
            .await
            .unwrap()
            .into_inner();
        let mut last = 0;
        for _ in 0..5 {
            let f = stream.message().await.unwrap().unwrap();
            let seq = f.header.unwrap().sequence;
            assert!(seq > last);
            last = seq;
            assert!(f.game.is_some());
        }

        // actions
        let trig = |name: &str, hold: Option<u32>| authed(TriggerGameActionRequest { action_name: name.into(), hold_ms: hold }, "dev-passphrase");
        let r = client.trigger_game_action(trig("v_bogus", None)).await.unwrap().into_inner();
        assert_eq!(r.status, TriggerGameActionStatus::UnknownAction as i32);
        let r = client.trigger_game_action(trig("v_lights", Some(300))).await.unwrap().into_inner();
        assert_eq!(r.status, TriggerGameActionStatus::HoldNotAllowed as i32);
        // wait until seated (Flight scenario starts 4 s before boarding)
        tokio::time::sleep(Duration::from_millis(4500)).await;
        let r = client.trigger_game_action(trig("v_lights", None)).await.unwrap().into_inner();
        assert_eq!(r.status, TriggerGameActionStatus::Ok as i32, "{}", r.message);
        let r = client.trigger_game_action(trig("v_lights", None)).await.unwrap().into_inner();
        assert_eq!(r.status, TriggerGameActionStatus::RateLimited as i32);

        // burst of wrong passphrases -> resource exhausted even with the right one
        for _ in 0..AUTH_MAX_FAILURES {
            let _ = client.list_triggerable_actions(authed(ListTriggerableActionsRequest {}, "bad")).await;
        }
        let e = client
            .list_triggerable_actions(authed(ListTriggerableActionsRequest {}, "dev-passphrase"))
            .await
            .unwrap_err();
        assert_eq!(e.code(), tonic::Code::ResourceExhausted);
        tokio::time::sleep(AUTH_WINDOW + Duration::from_millis(50)).await;
        assert!(client
            .list_triggerable_actions(authed(ListTriggerableActionsRequest {}, "dev-passphrase"))
            .await
            .is_ok());

        let _ = stop_tx.send(());
        drop(stream);
        let _ = tokio::time::timeout(Duration::from_secs(2), server).await;
    }
}
