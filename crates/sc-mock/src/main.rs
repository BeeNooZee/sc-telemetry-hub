//! `sc-mock`: fake Star Citizen telemetry gRPC server.

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::anyhow;
use clap::Parser;
use sc_mock::{Scenario, ServeOptions};

#[derive(Debug, Parser)]
#[command(name = "sc-mock", version, about = "Fake Star Citizen 5.0 telemetry gRPC server")]
struct Args {
    /// Listen address.
    #[arg(long, default_value = "127.0.0.1:2942")]
    addr: SocketAddr,
    /// Passphrase expected in "authorization: Bearer <passphrase>".
    #[arg(long, default_value = "dev-passphrase")]
    passphrase: String,
    /// Interval between telemetry frames, in milliseconds (50 = 20 Hz).
    #[arg(long, default_value_t = 50)]
    interval_ms: u64,
    /// Scripted scenario: tour, flight, quantum, combat or eva (all loop the full tour).
    #[arg(long, default_value = "tour")]
    scenario: String,
    /// Include GameFrame.debug (performance / network / shard info).
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    debug_info: bool,
    /// Allow TriggerGameAction (otherwise every action is FILTERED).
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    actions_enabled: bool,
    /// Seed for the simulation noise.
    #[arg(long, default_value_t = 42)]
    seed: u64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args = Args::parse();
    let scenario = Scenario::parse(&args.scenario).ok_or_else(|| {
        anyhow!("unknown scenario {:?} (expected one of {:?})", args.scenario, Scenario::NAMES)
    })?;
    sc_mock::serve(ServeOptions {
        addr: args.addr,
        passphrase: args.passphrase,
        interval: Duration::from_millis(args.interval_ms.max(1)),
        scenario,
        debug_info: args.debug_info,
        actions_enabled: args.actions_enabled,
        seed: args.seed,
    })
    .await
}
