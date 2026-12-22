//! Problem report: a text file the player reads, then gives to whoever helps. Nothing is sent.
//!
//! The app keeps a small technical log and the last internal error (panic) next to its data.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sc_core::AppConfig;

/// The log stops growing there.
const LOG_MAX: usize = 1_000_000;
/// Lines of each log copied to the report.
const LOG_LINES: usize = 150;

fn data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "sc-telemetry-hub").map(|d| d.data_dir().to_path_buf())
}

struct LogFile {
    file: std::fs::File,
    left: usize,
}

impl Write for LogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.len() <= self.left {
            self.left -= buf.len();
            self.file.write_all(buf)?;
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// Log on the console and in `app.log`; the one of the last launch becomes `app.previous.log`.
pub fn init_log() {
    use tracing_subscriber::{fmt::writer::MakeWriterExt, EnvFilter};
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sc_telemetry_hub=debug"));
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    let file = data_dir().and_then(|d| {
        std::fs::create_dir_all(&d).ok()?;
        let path = d.join("app.log");
        let _ = std::fs::rename(&path, d.join("app.previous.log"));
        std::fs::File::create(path).ok()
    });
    match file {
        Some(file) => log.with_ansi(false).with_writer(std::io::stdout.and(Mutex::new(LogFile { file, left: LOG_MAX }))).init(),
        None => log.init(),
    }
    tracing::info!("start, version {}", env!("CARGO_PKG_VERSION"));
}

/// Keeps the text of an internal error for the next report.
pub fn keep_crashes() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(d) = data_dir() {
            let thread = std::thread::current();
            let text = format!(
                "{} · version {} · thread {}\n{info}\n{}\n",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                env!("CARGO_PKG_VERSION"),
                thread.name().unwrap_or("?"),
                std::backtrace::Backtrace::force_capture(),
            );
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(d.join("crash.txt"), text);
        }
        before(info);
    }));
}

pub fn crash_kept() -> bool {
    data_dir().is_some_and(|d| d.join("crash.txt").exists())
}

pub fn forget_crash() {
    if let Some(d) = data_dir() {
        let _ = std::fs::remove_file(d.join("crash.txt"));
    }
}

/// Removes what identifies the player or opens their game.
pub struct Cleaner {
    /// (text to hide, what replaces it), longest first.
    hide: Vec<(String, &'static str)>,
}

impl Cleaner {
    pub fn new(cfg: &AppConfig, player: Option<&str>, home: Option<&Path>) -> Self {
        let mut hide = Vec::new();
        let mut add = |t: &str, by| {
            // Shorter texts would match anywhere.
            if t.trim().len() >= 3 {
                hide.push((t.trim().to_string(), by));
            }
        };
        add(&cfg.passphrase, "<passphrase>");
        add(&cfg.remote_code, "<code>");
        add(&crate::remote::pretty_code(&cfg.remote_code), "<code>");
        add(player.unwrap_or_default(), "<joueur>");
        if let Some(h) = home {
            let full = h.to_string_lossy();
            add(&full, "~");
            // As written by `{:?}` on Windows, and with the other slash.
            add(&full.replace('\\', "\\\\"), "~");
            add(&full.replace('\\', "/"), "~");
            add(full.rsplit(['\\', '/']).next().unwrap_or_default(), "<utilisateur>");
        }
        hide.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
        Self { hide }
    }

    pub fn clean(&self, text: &str) -> String {
        let text = self.hide.iter().fold(text.to_string(), |t, (what, by)| replace_any_case(&t, what, by));
        hide_addresses(&text)
    }
}

/// Case is ignored for ASCII letters only, so that positions stay the same.
fn replace_any_case(text: &str, what: &str, by: &str) -> String {
    let (low, what) = (text.to_ascii_lowercase(), what.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (i, m) in low.match_indices(&what) {
        out.push_str(&text[from..i]);
        out.push_str(by);
        from = i + m.len();
    }
    out + &text[from..]
}

/// IPv4 addresses, except the one of the computer itself.
fn hide_addresses(text: &str) -> String {
    let part = |c: char| c.is_ascii_digit() || c == '.';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(part) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
        let word = &rest[..end];
        let ip = word.trim_end_matches('.').parse::<std::net::Ipv4Addr>();
        out.push_str(if ip.is_ok_and(|a| !a.is_loopback() && !a.is_unspecified()) { "<adresse>" } else { word });
        rest = &rest[end..];
    }
    out + rest
}

/// End of a log without the debug lines, which can hold game events.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.contains(" DEBUG ") && !l.contains(" TRACE ")).collect();
    lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
}

/// `facts`: (label, value) lines gathered by the app. Chosen one by one: the settings are never
/// copied as a whole.
pub fn build(facts: &[(&str, String)], cleaner: &Cleaner) -> String {
    let mut out = String::from("SC TELEMETRY HUB · RAPPORT DE PROBLÈME\n\n");
    for (k, v) in facts {
        out += &format!("{k} : {v}\n");
    }
    let dir = data_dir();
    for (title, file) in
        [("DERNIÈRE ERREUR INTERNE", "crash.txt"), ("JOURNAL TECHNIQUE", "app.log"), ("LANCEMENT PRÉCÉDENT", "app.previous.log")]
    {
        let text = dir.as_ref().and_then(|d| std::fs::read(d.join(file)).ok());
        let text = text.map(|t| tail(&String::from_utf8_lossy(&t))).filter(|t| !t.trim().is_empty());
        out += &format!("\n--- {title}\n{}\n", text.as_deref().unwrap_or("(rien)"));
    }
    cleaner.clean(&out)
}

/// Writes the report in the downloads folder, or next to the data of the app.
pub fn save(text: &str) -> anyhow::Result<PathBuf> {
    let name = format!("sc-hub-rapport-{}.txt", chrono::Local::now().format("%Y-%m-%d-%Hh%Mm%S"));
    let downloads = directories::UserDirs::new().and_then(|u| u.download_dir().map(Path::to_path_buf));
    let mut last = anyhow::anyhow!("no folder available");
    for dir in [downloads, data_dir()].into_iter().flatten() {
        let path = dir.join(&name);
        // The byte order mark lets every Windows editor read the accents.
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, format!("\u{feff}{text}"))) {
            Ok(()) => return Ok(path),
            Err(e) => last = e.into(),
        }
    }
    Err(last)
}

/// Opens the file manager on `path`.
pub fn show_in_folder(path: &Path) {
    let dir = path.parent().unwrap_or(path);
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        tracing::warn!("open folder: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_private_is_left() {
        let cfg = AppConfig { passphrase: "S3cret-Phrase".into(), remote_code: "ABCDEFGHJKLM".into(), ..Default::default() };
        let c = Cleaner::new(&cfg, Some("Zed_Pilot"), Some(Path::new("C:\\Users\\Jeanne")));
        let text = "auth s3cret-phrase; ABCD-EFGH-JKLM / abcdefghjklm; é ZED_PILOT\n\
                    C:\\Users\\Jeanne\\a.toml C:\\\\Users\\\\Jeanne\\\\b c:/users/jeanne/c \\\\pc\\Jeanne\n\
                    http://192.168.1.20:2950 127.0.0.1:2942 0.3.0 12.5 81.2.3.4.";
        let out = c.clean(text);
        for no in ["cret", "ABCD", "abcd", "pilot", "PILOT", "jeanne", "Jeanne", "192.168", "81.2"] {
            assert!(!out.contains(no), "{no} in {out}");
        }
        for yes in ["127.0.0.1:2942", "0.3.0", "12.5", "~\\a.toml", ":2950", "é <joueur>"] {
            assert!(out.contains(yes), "{yes} not in {out}");
        }
    }

    #[test]
    fn empty_settings_hide_nothing() {
        let c = Cleaner::new(&AppConfig::default(), None, None);
        assert_eq!(c.clean("texte normal"), "texte normal");
    }

    #[test]
    fn debug_lines_stay_out() {
        assert_eq!(tail("a  INFO x\nb DEBUG secret place\nc  WARN y"), "a  INFO x\nc  WARN y");
    }

    #[test]
    fn the_log_stops_at_its_limit() {
        let path = std::env::temp_dir().join(format!("sc-hub-log-{}", std::process::id()));
        let mut l = LogFile { file: std::fs::File::create(&path).unwrap(), left: 10 };
        for _ in 0..5 {
            l.write_all(b"1234").unwrap();
        }
        assert_eq!(std::fs::read(&path).unwrap().len(), 8);
        std::fs::remove_file(path).unwrap();
    }
}
