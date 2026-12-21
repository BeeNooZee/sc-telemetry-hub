//! Channel construction and bearer-token authentication.

use std::time::Duration;

use sc_proto::game_telemetry_service_client::GameTelemetryServiceClient;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::service::interceptor::InterceptedService;
use tonic::transport::{Channel, Endpoint};

use crate::{ClientConfig, ClientError};

pub(crate) type Client = GameTelemetryServiceClient<InterceptedService<Channel, AuthInterceptor>>;

/// Adds `authorization: Bearer <passphrase>` to every request.
#[derive(Clone)]
pub(crate) struct AuthInterceptor {
    value: MetadataValue<Ascii>,
}

impl AuthInterceptor {
    pub(crate) fn new(passphrase: &str) -> Result<Self, ClientError> {
        if !passphrase.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
            return Err(ClientError::InvalidPassphrase);
        }
        let value = format!("Bearer {passphrase}")
            .parse::<MetadataValue<Ascii>>()
            .map_err(|_| ClientError::InvalidPassphrase)?;
        Ok(Self { value })
    }
}

impl tonic::service::Interceptor for AuthInterceptor {
    fn call(&mut self, mut req: tonic::Request<()>) -> Result<tonic::Request<()>, tonic::Status> {
        req.metadata_mut().insert("authorization", self.value.clone());
        Ok(req)
    }
}

pub(crate) fn endpoint(config: &ClientConfig) -> Result<Endpoint, ClientError> {
    let ep = Endpoint::from_shared(config.endpoint.trim().to_string())
        .map_err(|e| ClientError::InvalidEndpoint(format!("{}: {e}", config.endpoint)))?;
    Ok(ep
        .connect_timeout(Duration::from_secs(3))
        .tcp_nodelay(true)
        .http2_keep_alive_interval(Duration::from_secs(10))
        .keep_alive_timeout(Duration::from_secs(5))
        .keep_alive_while_idle(true))
}

/// Full error chain of a transport error (tonic's Display alone is just "transport error").
pub(crate) fn error_chain(e: &dyn std::error::Error) -> String {
    let mut msg = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    msg
}

pub(crate) async fn connect(config: &ClientConfig) -> Result<Client, ClientError> {
    let auth = AuthInterceptor::new(&config.passphrase)?;
    let channel = endpoint(config)?
        .connect()
        .await
        .map_err(|e| ClientError::Transport(error_chain(&e)))?;
    Ok(GameTelemetryServiceClient::with_interceptor(channel, auth))
}
