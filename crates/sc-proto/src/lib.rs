//! Generated Rust types for the official Star Citizen Telemetry API.
//! Source: proto files from the Star Citizen SDK 5.0 (copied from cig-oss/sc-stardeck-plugin).
#![allow(clippy::all)]

pub mod v1 {
    tonic::include_proto!("sc.game.telemetry.v1");
}

pub use v1::*;

/// Default address of the game's local telemetry server.
pub const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:2942";
