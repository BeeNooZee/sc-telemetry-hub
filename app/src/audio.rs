//! Alert sounds: short generated tones (no audio files), played from a dedicated thread.

use std::num::NonZero;
use std::sync::mpsc::{channel, Sender};

use sc_core::{AlertKind, AlertSeverity};

const RATE: u32 = 44_100;

/// Notes of a sound: frequency (Hz, 0 = silence) and duration (ms).
type Notes = &'static [(f32, u32)];

const MISSILE: Notes = &[(1480.0, 70), (0.0, 40), (1480.0, 70), (0.0, 40), (1480.0, 70), (0.0, 40), (1480.0, 160)];
const CRITICAL: Notes = &[(880.0, 140), (587.0, 180), (880.0, 140), (587.0, 220)];
const CAUTION: Notes = &[(660.0, 110), (0.0, 50), (880.0, 160)];

fn notes(kind: AlertKind) -> Notes {
    match (kind, kind.severity()) {
        (AlertKind::Missile, _) => MISSILE,
        (_, AlertSeverity::Critical) => CRITICAL,
        (_, AlertSeverity::Caution) => CAUTION,
    }
}

fn samples(notes: Notes) -> Vec<f32> {
    let mut out = Vec::new();
    for &(freq, ms) in notes {
        let n = RATE * ms / 1000;
        // Short fades: no clicks at note boundaries.
        let fade = (RATE / 200) as f32;
        for i in 0..n {
            let env = (i as f32 / fade).min((n - i) as f32 / fade).min(1.0);
            let ph = std::f32::consts::TAU * freq * i as f32 / RATE as f32;
            out.push((ph.sin() * 0.8 + (2.0 * ph).sin() * 0.2) * env * 0.6);
        }
    }
    out
}

fn play(notes: Notes, volume: f32) -> anyhow::Result<()> {
    // The device is opened for each sound, so a headset plugged in later is picked up.
    let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(volume);
    player.append(rodio::buffer::SamplesBuffer::new(
        NonZero::<u16>::MIN,
        NonZero::new(RATE).expect("non-zero rate"),
        samples(notes),
    ));
    player.sleep_until_end();
    Ok(())
}

/// Handle to the sound thread, started at the first sound.
#[derive(Default)]
pub struct AlertAudio {
    tx: Option<Sender<(AlertKind, f32)>>,
}

impl AlertAudio {
    /// Queues the sound of `kind`; `volume` is 0-100.
    pub fn play(&mut self, kind: AlertKind, volume: u32) {
        if volume == 0 {
            return;
        }
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = channel::<(AlertKind, f32)>();
            let spawned = std::thread::Builder::new().name("alert-audio".into()).spawn(move || {
                while let Ok(first) = rx.recv() {
                    // Several alerts at once: only the most important one sounds.
                    let (kind, vol) = rx.try_iter().chain([first]).min_by_key(|(k, _)| *k).unwrap_or(first);
                    if let Err(e) = play(notes(kind), vol) {
                        tracing::warn!("alert sound: {e:#}");
                    }
                }
            });
            if let Err(e) = spawned {
                tracing::warn!("alert sound thread: {e}");
            }
            tx
        });
        let _ = tx.send((kind, volume.min(100) as f32 / 100.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a sound card: `cargo test -p sc-telemetry-hub -- --ignored` (almost silent).
    #[test]
    #[ignore]
    fn plays_on_the_default_device() {
        play(CAUTION, 0.01).unwrap();
    }

    #[test]
    fn tones_stay_in_range_and_start_silent() {
        for n in [MISSILE, CRITICAL, CAUTION] {
            let s = samples(n);
            assert!(!s.is_empty());
            assert!(s.iter().all(|v| v.abs() <= 1.0));
            assert!(s[0].abs() < 1e-3 && s[s.len() - 1].abs() < 0.05);
        }
    }
}
