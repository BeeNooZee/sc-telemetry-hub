//! JSONL session log: one `EventLogEntry` per line in `<data_dir>/sessions/<YYYY-MM-DD>.jsonl`.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::EventLogEntry;

#[derive(Debug, Clone)]
pub struct SessionLogger {
    dir: PathBuf,
}

impl SessionLogger {
    /// Logger writing into the OS data dir (`.../sc-telemetry-hub/sessions`).
    pub fn new_default() -> Option<Self> {
        crate::project_dirs().map(|d| Self::with_dir(d.data_dir().join("sessions")))
    }

    /// Logger writing into an explicit directory.
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// File the entry would be written to (date of the entry, local time).
    pub fn path_for(&self, entry: &EventLogEntry) -> PathBuf {
        self.dir.join(format!("{}.jsonl", entry.at.format("%Y-%m-%d")))
    }

    /// Append one entry as a JSON line (creates directories/files as needed).
    pub fn append(&self, entry: &EventLogEntry) -> anyhow::Result<()> {
        self.append_all(std::slice::from_ref(entry))
    }

    /// Append several entries.
    pub fn append_all(&self, entries: &[EventLogEntry]) -> anyhow::Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let mut current: Option<(PathBuf, std::fs::File)> = None;
        for e in entries {
            let path = self.path_for(e);
            if current.as_ref().map(|(p, _)| p != &path).unwrap_or(true) {
                let f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
                current = Some((path, f));
            }
            let (_, f) = current.as_mut().expect("file opened above");
            let line = serde_json::to_string(e)?;
            writeln!(f, "{line}")?;
        }
        Ok(())
    }

    /// Entries logged between two moments, oldest first. Unreadable lines are skipped.
    pub fn read(
        &self,
        from: chrono::DateTime<chrono::Local>,
        to: chrono::DateTime<chrono::Local>,
    ) -> anyhow::Result<Vec<EventLogEntry>> {
        let mut out = Vec::new();
        let mut day = from.date_naive();
        while day <= to.date_naive() {
            match std::fs::read_to_string(self.dir.join(format!("{}.jsonl", day.format("%Y-%m-%d")))) {
                Ok(text) => out.extend(
                    text.lines()
                        .filter_map(|l| serde_json::from_str::<EventLogEntry>(l).ok())
                        .filter(|e| e.at >= from && e.at <= to),
                ),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let Some(next) = day.succ_opt() else { break };
            day = next;
        }
        out.sort_by_key(|e| e.at);
        Ok(out)
    }
}
