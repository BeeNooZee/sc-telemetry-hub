//! Client for the official Star Citizen Telemetry API (gRPC, 127.0.0.1:2942).
//!
//! CONTRACT (used by `app` — do not change signatures without updating the app):
//! - [`ClientConfig`], [`ConnectionStatus`], [`ClientEvent`], [`ClientError`]
//! - [`TelemetryHandle::spawn`], [`TelemetryHandle::update_config`], [`TelemetryHandle::shutdown`]
//! - [`list_actions`], [`trigger_action`]

use sc_proto::{TelemetryStreamResponse, TriggerGameActionResponse, TriggerableAction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    /// e.g. "http://127.0.0.1:2942"
    pub endpoint: String,
    /// Passphrase from Options > Comms, FOIP, VR & Head Tracking > Game Telemetry Passphrase
    pub passphrase: String,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self { endpoint: sc_proto::DEFAULT_ENDPOINT.to_string(), passphrase: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionStatus {
    Disconnected,
    Connecting,
    /// Stream open and receiving frames
    Connected,
    /// UNAUTHENTICATED: missing/wrong/regenerated passphrase. The loop waits for a new config.
    AuthFailed(String),
    /// RESOURCE_EXHAUSTED: too many bad passphrases, retry after ~1s
    RateLimited(String),
    /// UNAVAILABLE / connection refused: game not running, telemetry disabled or no passphrase yet
    Unavailable(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub enum ClientEvent {
    Status(ConnectionStatus),
    Frame(Box<TelemetryStreamResponse>),
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("invalid endpoint: {0}")]
    InvalidEndpoint(String),
    #[error("invalid passphrase (must be printable ASCII)")]
    InvalidPassphrase,
    #[error("transport error: {0}")]
    Transport(String),
    #[error("gRPC error {code:?}: {message}")]
    Status { code: tonic::Code, message: String },
}

/// Handle to the background streaming task (auto-reconnect with backoff).
pub struct TelemetryHandle {
    // implementation-defined
}

impl TelemetryHandle {
    /// Spawn the streaming loop on `rt`. Events are delivered on the returned std receiver
    /// (non-blocking `try_recv` friendly for an egui UI). `on_event` is called after each event
    /// is sent (use it to request a UI repaint).
    pub fn spawn(
        rt: &tokio::runtime::Handle,
        config: ClientConfig,
        on_event: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) -> (Self, std::sync::mpsc::Receiver<ClientEvent>) {
        let _ = (rt, config, on_event);
        todo!("agent: client")
    }

    /// Replace endpoint/passphrase; the stream reconnects with the new values.
    pub fn update_config(&self, config: ClientConfig) {
        let _ = config;
        todo!("agent: client")
    }

    /// Stop the background task.
    pub fn shutdown(&self) {
        todo!("agent: client")
    }
}

/// ListTriggerableActions (requires "Game Telemetry Actions" = Yes in game).
pub async fn list_actions(config: &ClientConfig) -> Result<Vec<TriggerableAction>, ClientError> {
    let _ = config;
    todo!("agent: client")
}

/// TriggerGameAction. `hold_ms` only for holdable actions (clamped to 10 s by the game).
pub async fn trigger_action(
    config: &ClientConfig,
    action_name: &str,
    hold_ms: Option<u32>,
) -> Result<TriggerGameActionResponse, ClientError> {
    let _ = (config, action_name, hold_ms);
    todo!("agent: client")
}
