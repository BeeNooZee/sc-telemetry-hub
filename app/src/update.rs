//! Looks for a newer release on GitHub. One anonymous request at startup, only when enabled:
//! nothing about the player, the game or the computer is sent.

use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/BeeNooZee/sc-telemetry-hub/releases/latest";
pub const RELEASES: &str = "https://github.com/BeeNooZee/sc-telemetry-hub/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    NotChecked,
    Checking,
    UpToDate,
    Available(String),
    Failed(String),
}

#[derive(Default)]
pub struct Updates {
    pub state: UpdateState,
    rx: Option<Receiver<Result<String, String>>>,
}

/// "v1.2.3" -> (1, 2, 3); None for anything else (pre-releases included).
fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

fn newer(tag: &str, current: &str) -> bool {
    matches!((parse(tag), parse(current)), (Some(t), Some(c)) if t > c)
}

fn fetch() -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("update-check")
        .build()
        .into();
    let body = agent
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    json["tag_name"].as_str().map(str::to_owned).ok_or_else(|| "no tag_name".to_string())
}

impl Updates {
    pub fn check(&mut self, ctx: &egui::Context) {
        if self.state == UpdateState::Checking {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch());
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.state = UpdateState::Checking;
    }

    pub fn poll(&mut self) {
        let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.rx = None;
        self.state = match r {
            Ok(tag) if newer(&tag, env!("CARGO_PKG_VERSION")) => UpdateState::Available(tag),
            Ok(_) => UpdateState::UpToDate,
            Err(e) => {
                tracing::info!("update check: {e}");
                UpdateState::Failed(e)
            }
        };
    }

    pub fn available(&self) -> Option<&str> {
        match &self.state {
            UpdateState::Available(v) => Some(v),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("v0.2.0", "0.1.9"));
        assert!(newer("v0.10.0", "0.9.0"));
        assert!(newer("1.0.0", "0.9.9"));
        for same_or_odd in ["v0.2.0", "v0.1.0", "v0.3.0-beta.1", "nightly", "", "v1", "v1.2.3.4"] {
            assert!(!newer(same_or_odd, "0.2.0"), "{same_or_odd}");
        }
    }

    /// Needs the network: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn github_answers() {
        assert!(parse(&fetch().unwrap()).is_some());
    }
}
