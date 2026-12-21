//! Background reconnect loop for `TelemetryStream`.

use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tonic::Code;

use crate::conn;
use crate::{ClientConfig, ClientError, ClientEvent, ConnectionStatus};

const MIN_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(5);
const RATE_LIMIT_WAIT: Duration = Duration::from_millis(1500);
const AUTH_RETRY: Duration = Duration::from_secs(10);
const WATCHDOG: Duration = Duration::from_secs(5);

/// The std receiver was dropped: the task must exit.
struct ReceiverGone;

struct Emitter {
    tx: Sender<ClientEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
    last: Option<ConnectionStatus>,
}

impl Emitter {
    fn send(&self, ev: ClientEvent) -> Result<(), ReceiverGone> {
        self.tx.send(ev).map_err(|_| ReceiverGone)?;
        (self.on_event)();
        Ok(())
    }

    /// Emit a status only if it differs from the previous one.
    fn status(&mut self, s: ConnectionStatus) -> Result<(), ReceiverGone> {
        if self.last.as_ref() == Some(&s) {
            return Ok(());
        }
        self.last = Some(s.clone());
        self.send(ClientEvent::Status(s))
    }

    fn in_error_state(&self) -> bool {
        matches!(
            self.last,
            Some(
                ConnectionStatus::AuthFailed(_)
                    | ConnectionStatus::RateLimited(_)
                    | ConnectionStatus::Unavailable(_)
                    | ConnectionStatus::Error(_)
            )
        )
    }
}

/// How a streaming session ended.
enum End {
    Shutdown,
    ReceiverGone,
    ConfigChanged,
    StreamEnded,
    Watchdog,
    Failed(ConnectionStatus),
}

impl From<ReceiverGone> for End {
    fn from(_: ReceiverGone) -> Self {
        End::ReceiverGone
    }
}

fn status_from_grpc(s: &tonic::Status) -> ConnectionStatus {
    let msg = if s.message().is_empty() { format!("{:?}", s.code()) } else { s.message().to_string() };
    match s.code() {
        Code::Unauthenticated => ConnectionStatus::AuthFailed(msg),
        Code::ResourceExhausted => ConnectionStatus::RateLimited(msg),
        Code::Unavailable => ConnectionStatus::Unavailable(msg),
        _ => ConnectionStatus::Error(format!("{:?}: {msg}", s.code())),
    }
}

/// One connect + TelemetryStream session. Returns when the stream stops for any reason.
async fn session(config: &ClientConfig, em: &mut Emitter, backoff: &mut Duration) -> End {
    if config.passphrase.is_empty() {
        return End::Failed(ConnectionStatus::AuthFailed("aucune passphrase configurée".into()));
    }
    let mut client = match conn::connect(config).await {
        Ok(c) => c,
        Err(ClientError::InvalidPassphrase) => {
            return End::Failed(ConnectionStatus::AuthFailed(
                "passphrase invalide (caractères ASCII imprimables uniquement)".into(),
            ))
        }
        Err(ClientError::InvalidEndpoint(m)) => return End::Failed(ConnectionStatus::Error(m)),
        Err(e) => return End::Failed(ConnectionStatus::Unavailable(e.to_string())),
    };
    let mut stream = match client.telemetry_stream(sc_proto::TelemetryStreamRequest {}).await {
        Ok(r) => r.into_inner(),
        Err(s) => return End::Failed(status_from_grpc(&s)),
    };
    loop {
        match tokio::time::timeout(WATCHDOG, stream.message()).await {
            Err(_) => return End::Watchdog,
            Ok(Ok(None)) => return End::StreamEnded,
            Ok(Err(s)) => return End::Failed(status_from_grpc(&s)),
            Ok(Ok(Some(frame))) => {
                if let Err(e) = em.status(ConnectionStatus::Connected) {
                    return e.into();
                }
                *backoff = MIN_BACKOFF;
                if let Err(e) = em.send(ClientEvent::Frame(Box::new(frame))) {
                    return e.into();
                }
            }
        }
    }
}

enum Wake {
    Elapsed,
    ConfigChanged,
    Shutdown,
}

async fn wait(
    d: Duration,
    config_rx: &mut watch::Receiver<ClientConfig>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> Wake {
    tokio::select! {
        biased;
        r = shutdown_rx.changed() => { let _ = r; Wake::Shutdown }
        r = config_rx.changed() => if r.is_ok() { Wake::ConfigChanged } else { Wake::Shutdown },
        _ = tokio::time::sleep(d) => Wake::Elapsed,
    }
}

pub(crate) async fn run(
    mut config_rx: watch::Receiver<ClientConfig>,
    mut shutdown_rx: watch::Receiver<bool>,
    tx: Sender<ClientEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
) {
    let mut em = Emitter { tx, on_event, last: None };
    let mut backoff = MIN_BACKOFF;
    let mut force_connecting = true;

    let end = loop {
        if *shutdown_rx.borrow_and_update() {
            break End::Shutdown;
        }
        let config = config_rx.borrow_and_update().clone();
        // During retries keep the last error visible instead of flickering through Connecting.
        if (force_connecting || !em.in_error_state())
            && em.status(ConnectionStatus::Connecting).is_err()
        {
            break End::ReceiverGone;
        }
        force_connecting = false;

        let end = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => End::Shutdown,
            r = config_rx.changed() => if r.is_ok() { End::ConfigChanged } else { End::Shutdown },
            end = session(&config, &mut em, &mut backoff) => end,
        };

        let delay = match end {
            End::Shutdown | End::ReceiverGone => break end,
            End::ConfigChanged => {
                tracing::debug!("telemetry config changed, reconnecting");
                backoff = MIN_BACKOFF;
                force_connecting = true;
                continue;
            }
            End::StreamEnded => {
                tracing::debug!("telemetry stream ended, reconnecting");
                force_connecting = true;
                next_backoff(&mut backoff)
            }
            End::Watchdog => {
                tracing::warn!("no telemetry frame for {WATCHDOG:?}, reconnecting");
                let s = ConnectionStatus::Error(format!(
                    "aucune trame reçue depuis {} s",
                    WATCHDOG.as_secs()
                ));
                if em.status(s).is_err() {
                    break End::ReceiverGone;
                }
                next_backoff(&mut backoff)
            }
            End::Failed(status) => {
                tracing::debug!(?status, "telemetry session failed");
                let delay = match &status {
                    ConnectionStatus::AuthFailed(_) => AUTH_RETRY,
                    ConnectionStatus::RateLimited(_) => RATE_LIMIT_WAIT.max(next_backoff(&mut backoff)),
                    _ => next_backoff(&mut backoff),
                };
                if em.status(status).is_err() {
                    break End::ReceiverGone;
                }
                delay
            }
        };

        match wait(delay, &mut config_rx, &mut shutdown_rx).await {
            Wake::Elapsed => {}
            Wake::ConfigChanged => {
                backoff = MIN_BACKOFF;
                force_connecting = true;
            }
            Wake::Shutdown => break End::Shutdown,
        }
    };

    if !matches!(end, End::ReceiverGone) {
        let _ = em.status(ConnectionStatus::Disconnected);
    }
}

/// Returns the current delay and doubles the stored backoff (capped).
fn next_backoff(backoff: &mut Duration) -> Duration {
    let d = *backoff;
    *backoff = (*backoff * 2).min(MAX_BACKOFF);
    d
}
