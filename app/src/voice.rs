//! Spoken alerts, with the voices installed on the computer (Windows and macOS).

use std::time::{Duration, Instant};

use sc_core::i18n::Lang;

/// Lets the alert sound start first.
const AFTER_SOUND: Duration = Duration::from_millis(650);

#[derive(Default)]
pub struct Voice {
    engine: Engine,
    next: Option<(Instant, String)>,
}

impl Voice {
    /// Says `text` soon; a newer alert replaces one that has not been said yet.
    pub fn say(&mut self, ctx: &egui::Context, text: &str, after_sound: bool) {
        let wait = if after_sound { AFTER_SOUND } else { Duration::ZERO };
        self.next = Some((Instant::now() + wait, text.to_string()));
        ctx.request_repaint_after(wait);
    }

    /// Called on each pass of the app. `volume` is 0-100.
    pub fn tick(&mut self, now: Instant, volume: u32, lang: Lang) {
        if self.next.as_ref().is_some_and(|(at, _)| *at <= now) {
            if let Some((_, text)) = self.next.take() {
                self.engine.speak(&text, volume.min(100) as f32 / 100.0, lang);
            }
        }
    }
}

/// False where the system offers no voice to the app.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "macos"));

#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
struct Engine {
    tts: Option<tts::Tts>,
    failed: bool,
    lang: Option<Lang>,
}

#[cfg(any(windows, target_os = "macos"))]
impl Engine {
    fn speak(&mut self, text: &str, volume: f32, lang: Lang) {
        if volume <= 0.0 || self.failed {
            return;
        }
        if let Err(e) = self.try_speak(text, volume, lang) {
            tracing::warn!("spoken alert: {e}");
            self.failed = self.tts.is_none();
        }
    }

    fn try_speak(&mut self, text: &str, volume: f32, lang: Lang) -> Result<(), tts::Error> {
        if self.tts.is_none() {
            self.tts = Some(tts::Tts::default()?);
        }
        let Some(t) = &mut self.tts else { return Ok(()) };
        let can = t.supported_features();
        if can.voice && self.lang != Some(lang) {
            let want = if lang == Lang::En { "en" } else { "fr" };
            // Without a voice for the language, the default one of the system speaks.
            if let Some(v) = t.voices()?.iter().find(|v| v.language().primary_language() == want) {
                t.set_voice(v)?;
            }
            self.lang = Some(lang);
        }
        if can.volume {
            let (lo, hi) = (t.min_volume(), t.max_volume());
            t.set_volume(lo + (hi - lo) * volume)?;
        }
        t.speak(text, true)?;
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[derive(Default)]
struct Engine;

#[cfg(not(any(windows, target_os = "macos")))]
impl Engine {
    fn speak(&mut self, _text: &str, _volume: f32, _lang: Lang) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the voices of the system: `cargo test -- --ignored` (almost silent).
    #[test]
    #[ignore]
    #[cfg(any(windows, target_os = "macos"))]
    fn speaks_both_languages() {
        let mut e = Engine::default();
        e.try_speak("Boucliers faibles", 0.01, Lang::Fr).unwrap();
        e.try_speak("Shields low", 0.01, Lang::En).unwrap();
    }

    #[test]
    fn waits_for_the_alert_sound() {
        let mut v = Voice::default();
        v.say(&egui::Context::default(), "test", true);
        v.tick(Instant::now(), 0, Lang::Fr);
        assert!(v.next.is_some());
        v.tick(Instant::now() + AFTER_SOUND, 0, Lang::Fr);
        assert!(v.next.is_none());
    }
}
