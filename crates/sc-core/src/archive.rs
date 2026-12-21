//! Past sessions: one [`SessionSummary`] per line in `<data_dir>/history.jsonl`.
//!
//! The running session is also saved regularly to `current.json`, so a crash or a killed
//! process loses at most the last interval: it is moved to the history at the next start.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::SessionSummary;

/// Shorter sessions are not worth keeping.
pub const MIN_SESSION_S: f64 = 60.0;

#[derive(Debug, Clone)]
pub struct SessionArchive {
    dir: PathBuf,
}

/// Totals and records over a set of sessions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryTotals {
    pub sessions: usize,
    pub duration_s: f64,
    pub uec_delta: i64,
    pub distance_flown_m: f64,
    pub quantum_jumps: u32,
    pub deaths: u32,
    pub contracts_completed: u32,
    pub best_uec: i64,
    pub longest_s: f64,
    pub max_speed: f32,
    pub max_g: f32,
}

impl HistoryTotals {
    pub fn of(sessions: &[SessionSummary]) -> Self {
        let mut t = Self { sessions: sessions.len(), ..Default::default() };
        for s in sessions {
            t.duration_s += s.duration_s;
            t.uec_delta += s.uec_delta;
            t.distance_flown_m += s.distance_flown_m;
            t.quantum_jumps += s.quantum_jumps;
            t.deaths += s.deaths;
            t.contracts_completed += s.contracts_completed;
            t.best_uec = t.best_uec.max(s.uec_delta);
            t.longest_s = t.longest_s.max(s.duration_s);
            t.max_speed = t.max_speed.max(s.max_speed);
            t.max_g = t.max_g.max(s.max_g);
        }
        t
    }
}

impl SessionArchive {
    /// Archive in the OS data dir.
    pub fn new_default() -> Option<Self> {
        crate::project_dirs().map(|d| Self::with_dir(d.data_dir()))
    }

    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("history.jsonl")
    }

    fn current_path(&self) -> PathBuf {
        self.dir.join("current.json")
    }

    fn worth_keeping(s: &SessionSummary) -> bool {
        s.started_at.is_some() && s.duration_s >= MIN_SESSION_S
    }

    /// Adds a finished session (ignored when too short) and drops its checkpoint.
    /// Returns true if it was written.
    pub fn append(&self, s: &SessionSummary) -> anyhow::Result<bool> {
        let keep = Self::worth_keeping(s);
        if keep {
            std::fs::create_dir_all(&self.dir)?;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.path())?;
            writeln!(f, "{}", serde_json::to_string(s)?)?;
        }
        remove_if_exists(&self.current_path())?;
        Ok(keep)
    }

    /// Saves the running session.
    pub fn checkpoint(&self, s: &SessionSummary) -> anyhow::Result<()> {
        if !Self::worth_keeping(s) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join("current.json.tmp");
        std::fs::write(&tmp, serde_json::to_string(s)?)?;
        std::fs::rename(&tmp, self.current_path())?;
        Ok(())
    }

    /// Moves the checkpoint left by a run that did not exit cleanly to the history.
    pub fn recover(&self) -> anyhow::Result<bool> {
        let text = match std::fs::read_to_string(self.current_path()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        match serde_json::from_str::<SessionSummary>(&text) {
            Ok(s) => self.append(&s),
            Err(e) => {
                tracing::warn!("unreadable session checkpoint: {e}");
                remove_if_exists(&self.current_path())?;
                Ok(false)
            }
        }
    }

    /// Every stored session, oldest first. Unreadable lines are skipped. The same session
    /// written twice (checkpoint, then the final version) counts once.
    pub fn load(&self) -> anyhow::Result<Vec<SessionSummary>> {
        let text = match std::fs::read_to_string(self.path()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out: Vec<SessionSummary> = Vec::new();
        for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            match serde_json::from_str::<SessionSummary>(line) {
                Ok(s) => match out.iter_mut().find(|o| o.started_at == s.started_at) {
                    Some(o) if s.duration_s >= o.duration_s => *o = s,
                    Some(_) => {}
                    None => out.push(s),
                },
                Err(e) => tracing::warn!("session history line {}: {e}", i + 1),
            }
        }
        out.sort_by_key(|s| s.started_at);
        Ok(out)
    }
}

fn remove_if_exists(p: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
