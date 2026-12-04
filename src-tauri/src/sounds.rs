//! The Dettatura's beeps (#6, #25): one when recording starts, a falling pair
//! on errors. Off with `dictation.sound = false` (the reducer then sends none).
//!
//! Tones are synthesised, so there are no sound files to ship. Each beep opens
//! the default output device for its length only: no stream stays open at
//! rest. Playback runs on its own thread: the Dettatura never waits on it.

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use parsel_core::dictation::Beep;

/// Loudness of a beep, out of 1.
const VOLUME: f32 = 0.18;
/// Fade in and out, so a beep does not click.
const FADE_MS: u32 = 8;

/// A note: frequency in Hz (0 for a pause) and length in ms.
type Note = (f32, u32);

fn notes(beep: Beep) -> &'static [Note] {
    match beep {
        Beep::Start => &[(880.0, 80)],
        Beep::Error => &[(440.0, 110), (0.0, 40), (330.0, 160)],
    }
}

/// Plays beeps one at a time, in order.
pub struct Sounds(Sender<Beep>);

impl Sounds {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Beep>();
        let spawned = std::thread::Builder::new()
            .name("suoni".into())
            .spawn(move || {
                for beep in rx {
                    if let Err(e) = play(beep) {
                        tracing::warn!(?beep, "beep not played: {e}");
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::error!("no sounds: {e}");
        }
        Sounds(tx)
    }

    pub fn beep(&self, beep: Beep) {
        let _ = self.0.send(beep);
    }
}

/// `beep` as mono samples at `rate`.
fn tone(beep: Beep, rate: u32) -> Vec<f32> {
    let mut out = Vec::new();
    for &(freq, ms) in notes(beep) {
        let n = (rate * ms / 1000) as usize;
        let fade = ((rate * FADE_MS / 1000) as usize).min(n / 2).max(1);
        out.extend((0..n).map(|i| {
            if freq == 0.0 {
                return 0.0;
            }
            let envelope = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
            let phase = i as f32 * freq * std::f32::consts::TAU / rate as f32;
            phase.sin() * VOLUME * envelope
        }));
    }
    out
}

fn play(beep: Beep) -> Result<(), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config = supported.config();
    let samples = tone(beep, config.sample_rate);
    let length = Duration::from_millis(samples.len() as u64 * 1000 / u64::from(config.sample_rate));
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, samples),
        SampleFormat::I16 => build::<i16>(&device, &config, samples),
        SampleFormat::I32 => build::<i32>(&device, &config, samples),
        SampleFormat::U16 => build::<u16>(&device, &config, samples),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    // The device's own buffer plays out after the last callback.
    std::thread::sleep(length + Duration::from_millis(150));
    Ok(())
}

/// An output stream of sample type `T` playing mono `samples` on every
/// channel, then silence.
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    samples: Vec<f32>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels);
    let mut next = samples.into_iter();
    device
        .build_output_stream::<T, _, _>(
            *config,
            move |data: &mut [T], _| {
                for frame in data.chunks_exact_mut(channels) {
                    let s = T::from_sample(next.next().unwrap_or(0.0));
                    frame.fill(s);
                }
            },
            |e| tracing::warn!("output stream error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beeps_are_short_quiet_and_start_and_end_silent() {
        for beep in [Beep::Start, Beep::Error] {
            let t = tone(beep, 48_000);
            let ms = t.len() * 1000 / 48_000;
            assert!((50..=400).contains(&ms), "{beep:?}: {ms} ms");
            assert!(t.iter().all(|s| s.abs() <= VOLUME), "{beep:?} too loud");
            assert!(
                t[0].abs() < 0.01 && t[t.len() - 1].abs() < 0.01,
                "{beep:?} clicks"
            );
        }
    }
}
