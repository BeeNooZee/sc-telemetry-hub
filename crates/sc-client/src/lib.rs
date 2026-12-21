//! Client for the official Star Citizen Telemetry API (gRPC, 127.0.0.1:2942).
//!
//! CONTRACT (used by `app` — do not change signatures without updating the app):
//! - [`ClientConfig`], [`ConnectionStatus`], [`ClientEvent`], [`ClientError`]
//! - [`TelemetryHandle::spawn`], [`TelemetryHandle::update_config`], [`TelemetryHandle::shutdown`]
//! - [`list_actions`], [`trigger_action`]
//!
//! Extra public items: [`describe_status`], [`validate_config`].

mod conn;
mod stream;

use sc_proto::{TelemetryStreamResponse, TriggerGameActionResponse, TriggerableAction};
use tokio::sync::watch;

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

impl From<tonic::Status> for ClientError {
    fn from(s: tonic::Status) -> Self {
        ClientError::Status { code: s.code(), message: s.message().to_string() }
    }
}

/// Check that the endpoint parses and the passphrase is printable ASCII, without connecting.
pub fn validate_config(config: &ClientConfig) -> Result<(), ClientError> {
    conn::endpoint(config)?;
    conn::AuthInterceptor::new(&config.passphrase)?;
    Ok(())
}

/// French, user-friendly hint explaining a connection status (for display in the UI).
pub fn describe_status(status: &ConnectionStatus) -> String {
    const MENU: &str = "Options > Comms, FOIP, VR & Head Tracking";
    match status {
        ConnectionStatus::Disconnected => "Déconnecté.".to_string(),
        ConnectionStatus::Connecting => "Connexion au jeu en cours…".to_string(),
        ConnectionStatus::Connected => "Connecté : réception de la télémétrie.".to_string(),
        ConnectionStatus::AuthFailed(_) => format!(
            "Passphrase invalide : copie-la depuis {MENU} > Game Telemetry Passphrase \
             (elle change si tu en génères une nouvelle)."
        ),
        ConnectionStatus::RateLimited(_) => {
            "Trop de tentatives avec une mauvaise passphrase : nouvel essai dans un instant."
                .to_string()
        }
        ConnectionStatus::Unavailable(_) => format!(
            "Jeu non lancé ou télémétrie désactivée : {MENU} > Game Telemetry = Oui \
             (et une passphrase doit être générée)."
        ),
        ConnectionStatus::Error(msg) => format!("Erreur de connexion : {msg}"),
    }
}

/// Handle to the background streaming task (auto-reconnect with backoff).
pub struct TelemetryHandle {
    config_tx: watch::Sender<ClientConfig>,
    shutdown_tx: watch::Sender<bool>,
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
        let (tx, rx) = std::sync::mpsc::channel();
        let (config_tx, config_rx) = watch::channel(config);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        rt.spawn(stream::run(config_rx, shutdown_rx, tx, on_event));
        (Self { config_tx, shutdown_tx }, rx)
    }

    /// Replace endpoint/passphrase; the stream reconnects with the new values.
    pub fn update_config(&self, config: ClientConfig) {
        self.config_tx.send_replace(config);
    }

    /// Stop the background task.
    pub fn shutdown(&self) {
        self.shutdown_tx.send_replace(true);
    }
}

impl Drop for TelemetryHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// ListTriggerableActions (requires "Game Telemetry Actions" = Yes in game).
pub async fn list_actions(config: &ClientConfig) -> Result<Vec<TriggerableAction>, ClientError> {
    let mut client = conn::connect(config).await?;
    let resp = client.list_triggerable_actions(sc_proto::ListTriggerableActionsRequest {}).await?;
    Ok(resp.into_inner().actions)
}

/// TriggerGameAction. `hold_ms` only for holdable actions (clamped to 10 s by the game).
pub async fn trigger_action(
    config: &ClientConfig,
    action_name: &str,
    hold_ms: Option<u32>,
) -> Result<TriggerGameActionResponse, ClientError> {
    let mut client = conn::connect(config).await?;
    let req = sc_proto::TriggerGameActionRequest { action_name: action_name.to_string(), hold_ms };
    Ok(client.trigger_game_action(req).await?.into_inner())
}
