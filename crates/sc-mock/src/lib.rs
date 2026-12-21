//! Fake Star Citizen telemetry server (`sc.game.telemetry.v1.GameTelemetryService`) for
//! development without the game.
//!
//! - [`sim::Simulator`]: network-free, scripted session generator (usable for a "demo mode").
//! - [`server`]: tonic gRPC server with the game's authentication rules.
//! - [`actions`]: catalog of triggerable actions.

pub mod actions;
pub mod server;
pub mod sim;

pub use server::{serve, serve_with_listener, serve_with_shutdown, MockService, ServeOptions};
pub use sim::{Scenario, Simulator};
