//! Integration tests against a tiny in-process GameTelemetryService server.
#![allow(clippy::result_large_err)]

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sc_client::{
    describe_status, list_actions, trigger_action, validate_config, ClientConfig, ClientError,
    ClientEvent, ConnectionStatus, TelemetryHandle,
};
use sc_proto::game_telemetry_service_server::{GameTelemetryService, GameTelemetryServiceServer};
use sc_proto::*;
use tokio_stream::wrappers::TcpListenerStream;
use tokio_stream::Stream;
use tonic::{Request, Response, Status};

const PASS: &str = "s3cret-Pass_phrase";

struct Mock {
    passphrase: String,
    /// Stop sending (but keep the stream open) after this many frames.
    stall_after: Option<u64>,
}

impl Mock {
    fn check<T>(&self, req: &Request<T>) -> Result<(), Status> {
        let expected = format!("Bearer {}", self.passphrase);
        match req.metadata().get("authorization").and_then(|v| v.to_str().ok()) {
            Some(v) if v == expected => Ok(()),
            _ => Err(Status::unauthenticated("bad passphrase")),
        }
    }
}

type FrameStream = Pin<Box<dyn Stream<Item = Result<TelemetryStreamResponse, Status>> + Send>>;

#[tonic::async_trait]
impl GameTelemetryService for Mock {
    type TelemetryStreamStream = FrameStream;

    async fn telemetry_stream(
        &self,
        req: Request<TelemetryStreamRequest>,
    ) -> Result<Response<Self::TelemetryStreamStream>, Status> {
        self.check(&req)?;
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        let stall_after = self.stall_after;
        tokio::spawn(async move {
            for seq in 0u64.. {
                if stall_after == Some(seq) {
                    tx.closed().await;
                    break;
                }
                let frame = TelemetryStreamResponse {
                    header: Some(FrameHeader { sequence: seq, game_time_unix_ms: 0 }),
                    ..Default::default()
                };
                if tx.send(Ok(frame)).await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        });
        Ok(Response::new(Box::pin(tokio_stream::wrappers::ReceiverStream::new(rx))))
    }

    async fn trigger_game_action(
        &self,
        req: Request<TriggerGameActionRequest>,
    ) -> Result<Response<TriggerGameActionResponse>, Status> {
        self.check(&req)?;
        let r = req.into_inner();
        let (status, message) = match (r.action_name.as_str(), r.hold_ms) {
            ("v_invoke_ping", Some(ms)) => (TriggerGameActionStatus::Ok, format!("held {ms}")),
            ("v_invoke_ping", None) => (TriggerGameActionStatus::Ok, "tap".to_string()),
            _ => (TriggerGameActionStatus::UnknownAction, String::new()),
        };
        Ok(Response::new(TriggerGameActionResponse { status: status as i32, message }))
    }

    async fn list_triggerable_actions(
        &self,
        req: Request<ListTriggerableActionsRequest>,
    ) -> Result<Response<ListTriggerableActionsResponse>, Status> {
        self.check(&req)?;
        Ok(Response::new(ListTriggerableActionsResponse {
            actions: vec![TriggerableAction {
                action_name: "v_invoke_ping".into(),
                category: "vehicle".into(),
                holdable: true,
            }],
        }))
    }
}

fn start_server(rt: &tokio::runtime::Runtime) -> String {
    start_server_with(rt, None)
}

fn start_server_with(rt: &tokio::runtime::Runtime, stall_after: Option<u64>) -> String {
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = listener.local_addr().unwrap();
    rt.spawn(
        tonic::transport::Server::builder()
            .add_service(GameTelemetryServiceServer::new(Mock { passphrase: PASS.into(), stall_after }))
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    format!("http://{addr}")
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap()
}

/// Wait for an event matching `pred`, returning it.
fn wait_for(
    rx: &Receiver<ClientEvent>,
    timeout: Duration,
    mut pred: impl FnMut(&ClientEvent) -> bool,
) -> Option<ClientEvent> {
    let deadline = Instant::now() + timeout;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(ev) if pred(&ev) => return Some(ev),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

fn noop() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

#[test]
fn wrong_passphrase_reports_auth_failed_then_recovers_on_update() {
    let rt = runtime();
    let endpoint = start_server(&rt);
    let cfg = ClientConfig { endpoint: endpoint.clone(), passphrase: "wrong".into() };
    let (handle, rx) = TelemetryHandle::spawn(rt.handle(), cfg, noop());

    let ev = wait_for(&rx, Duration::from_secs(5), |e| {
        matches!(e, ClientEvent::Status(ConnectionStatus::AuthFailed(_)))
    });
    assert!(ev.is_some(), "expected AuthFailed status");

    // Must not spin: no further status events right after AuthFailed.
    assert!(wait_for(&rx, Duration::from_millis(800), |_| true).is_none());

    handle.update_config(ClientConfig { endpoint, passphrase: PASS.into() });
    let ev = wait_for(&rx, Duration::from_secs(5), |e| matches!(e, ClientEvent::Frame(_)));
    assert!(ev.is_some(), "expected frames after updating passphrase");
}

#[test]
fn frames_flow_and_shutdown_emits_disconnected() {
    let rt = runtime();
    let endpoint = start_server(&rt);
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let (handle, rx) = TelemetryHandle::spawn(
        rt.handle(),
        ClientConfig { endpoint, passphrase: PASS.into() },
        Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }),
    );

    let mut statuses = Vec::new();
    let mut seqs = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while seqs.len() < 5 && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(ClientEvent::Status(s)) => statuses.push(s),
            Ok(ClientEvent::Frame(f)) => seqs.push(f.header.unwrap().sequence),
            Err(_) => {}
        }
    }
    assert_eq!(seqs, vec![0, 1, 2, 3, 4]);
    assert_eq!(statuses, vec![ConnectionStatus::Connecting, ConnectionStatus::Connected]);
    // The callback runs just after each event is sent: the last one may still be on its way.
    while calls.load(Ordering::SeqCst) < 7 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(calls.load(Ordering::SeqCst) >= 7);

    handle.shutdown();
    let ev = wait_for(&rx, Duration::from_secs(3), |e| {
        matches!(e, ClientEvent::Status(ConnectionStatus::Disconnected))
    });
    assert!(ev.is_some(), "expected Disconnected after shutdown");
}

#[test]
fn drop_handle_stops_task() {
    let rt = runtime();
    let endpoint = start_server(&rt);
    let (handle, rx) =
        TelemetryHandle::spawn(rt.handle(), ClientConfig { endpoint, passphrase: PASS.into() }, noop());
    assert!(wait_for(&rx, Duration::from_secs(5), |e| matches!(e, ClientEvent::Frame(_))).is_some());
    drop(handle);
    assert!(wait_for(&rx, Duration::from_secs(3), |e| {
        matches!(e, ClientEvent::Status(ConnectionStatus::Disconnected))
    })
    .is_some());
    // Sender side is dropped once the task exits.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            _ if Instant::now() > deadline => panic!("task did not exit"),
            _ => {}
        }
    }
}

#[test]
fn no_server_reports_unavailable() {
    let rt = runtime();
    // Bind then drop to get a (very likely) closed port.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let cfg = ClientConfig { endpoint: format!("http://127.0.0.1:{port}"), passphrase: PASS.into() };
    let (_handle, rx) = TelemetryHandle::spawn(rt.handle(), cfg, noop());
    let ev = wait_for(&rx, Duration::from_secs(5), |e| {
        matches!(e, ClientEvent::Status(ConnectionStatus::Unavailable(_)))
    });
    assert!(ev.is_some());
}

#[test]
fn list_and_trigger_actions() {
    let rt = runtime();
    let endpoint = start_server(&rt);
    let cfg = ClientConfig { endpoint, passphrase: PASS.into() };

    let actions = rt.block_on(list_actions(&cfg)).unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].action_name, "v_invoke_ping");
    assert!(actions[0].holdable);

    let r = rt.block_on(trigger_action(&cfg, "v_invoke_ping", Some(1500))).unwrap();
    assert_eq!(r.status, TriggerGameActionStatus::Ok as i32);
    assert_eq!(r.message, "held 1500");

    let r = rt.block_on(trigger_action(&cfg, "v_invoke_ping", None)).unwrap();
    assert_eq!(r.message, "tap");

    let r = rt.block_on(trigger_action(&cfg, "nope", None)).unwrap();
    assert_eq!(r.status, TriggerGameActionStatus::UnknownAction as i32);

    let bad = ClientConfig { passphrase: "wrong".into(), ..cfg.clone() };
    match rt.block_on(list_actions(&bad)) {
        Err(ClientError::Status { code, .. }) => assert_eq!(code, tonic::Code::Unauthenticated),
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn errors_for_bad_config() {
    let rt = runtime();
    let bad_pass = ClientConfig { passphrase: "é\n".into(), ..Default::default() };
    assert!(matches!(validate_config(&bad_pass), Err(ClientError::InvalidPassphrase)));
    assert!(matches!(rt.block_on(list_actions(&bad_pass)), Err(ClientError::InvalidPassphrase)));

    let bad_ep = ClientConfig { endpoint: "not a uri".into(), passphrase: PASS.into() };
    assert!(matches!(validate_config(&bad_ep), Err(ClientError::InvalidEndpoint(_))));

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let closed = ClientConfig { endpoint: format!("http://127.0.0.1:{port}"), passphrase: PASS.into() };
    assert!(matches!(rt.block_on(list_actions(&closed)), Err(ClientError::Transport(_))));
}

#[test]
fn describe_status_is_french() {
    assert!(describe_status(&ConnectionStatus::Unavailable(String::new())).contains("Game Telemetry = Oui"));
    assert!(describe_status(&ConnectionStatus::AuthFailed(String::new())).contains("Passphrase invalide"));
}

#[test]
fn watchdog_reconnects_when_frames_stop() {
    let rt = runtime();
    let endpoint = start_server_with(&rt, Some(2));
    let (_handle, rx) =
        TelemetryHandle::spawn(rt.handle(), ClientConfig { endpoint, passphrase: PASS.into() }, noop());
    let ev = wait_for(&rx, Duration::from_secs(8), |e| {
        matches!(e, ClientEvent::Status(ConnectionStatus::Error(_)))
    });
    assert!(ev.is_some(), "expected watchdog error");
    // Reconnects and gets a fresh stream starting at sequence 0.
    let ev = wait_for(&rx, Duration::from_secs(3), |e| matches!(e, ClientEvent::Frame(_)));
    match ev {
        Some(ClientEvent::Frame(f)) => assert_eq!(f.header.unwrap().sequence, 0),
        other => panic!("expected frame after reconnect, got {other:?}"),
    }
}
