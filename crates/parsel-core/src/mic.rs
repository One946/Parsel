//! The microphone: cpal capture, a lock-free ring buffer to the polling
//! thread, and rubato down to the Motore's 16 kHz (#5, #23). Behind the `mic`
//! feature: the app records with it, and so does `parsel-bench record` (#28),
//! so the reference clips go through the same capture as a Dettatura.
//!
//! The stream is opened at the start of each Dettatura and closed at the end,
//! so the OS shows the microphone in use only while recording.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::audio::{AudioError, AudioSource, FRAME_MS, Level, LevelMeter, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use rubato::audioadapter::Adapter;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

/// Seconds of audio the ring buffer holds between two polls. The runtime
/// polls every 50 ms; the margin covers a stalled thread.
const RING_SECONDS: usize = 2;

/// Records from the chosen input device, or the system's default.
#[derive(Default)]
pub struct CpalSource {
    /// A device name; `None` for the system's default.
    device: Option<String>,
    rec: Option<Recording>,
}

impl CpalSource {
    /// The chosen device if it is there, else the system's default.
    fn input_device(&self) -> Option<cpal::Device> {
        let host = cpal::default_host();
        if let Some(name) = &self.device {
            let found = host
                .input_devices()
                .ok()
                .and_then(|mut devices| devices.find(|d| device_name(d).as_deref() == Some(name)));
            if found.is_some() {
                return found;
            }
            tracing::warn!(
                device = name,
                "microphone not found: using the system default"
            );
        }
        host.default_input_device()
    }
}

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_owned())
}

/// The names of the input devices, for the settings.
pub fn microphones() -> Vec<String> {
    let mut names: Vec<String> = cpal::default_host()
        .input_devices()
        .map(|devices| devices.filter_map(|d| device_name(&d)).collect())
        .unwrap_or_default();
    names.dedup();
    names
}

/// One open stream and what it captured so far.
struct Recording {
    /// Kept alive: dropping it closes the stream.
    _stream: cpal::Stream,
    rx: rtrb::Consumer<f32>,
    failed: Arc<AtomicBool>,
    rate: u32,
    meter: LevelMeter,
    /// Mono samples at `rate`.
    pcm: Vec<f32>,
}

impl Recording {
    /// Moves what the callback captured into `pcm`; returns the new part.
    fn drain(&mut self) -> &[f32] {
        let start = self.pcm.len();
        let n = self.rx.slots();
        if let Ok(chunk) = self.rx.read_chunk(n) {
            self.pcm.extend(chunk);
        }
        &self.pcm[start..]
    }
}

impl AudioSource for CpalSource {
    fn available(&mut self) -> bool {
        self.input_device().is_some()
    }

    fn select(&mut self, device: Option<String>) {
        self.device = device;
    }

    fn start(&mut self) -> Result<(), AudioError> {
        self.rec = None;
        let device = self.input_device().ok_or(AudioError::NoDevice)?;
        let supported = device
            .default_input_config()
            .map_err(|e| AudioError::Stream(e.to_string()))?;
        let format = supported.sample_format();
        let config = supported.config();
        let channels = usize::from(config.channels);
        let rate = config.sample_rate;

        let (tx, rx) = rtrb::RingBuffer::new(rate as usize * RING_SECONDS);
        let failed = Arc::new(AtomicBool::new(false));
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, channels, tx, failed.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, channels, tx, failed.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, channels, tx, failed.clone()),
            SampleFormat::U16 => build::<u16>(&device, config, channels, tx, failed.clone()),
            other => {
                return Err(AudioError::Stream(format!(
                    "unsupported sample format {other}"
                )));
            }
        }?;
        stream
            .play()
            .map_err(|e| AudioError::Stream(e.to_string()))?;
        tracing::info!(
            device = device
                .description()
                .map(|d| d.to_string())
                .unwrap_or_default(),
            rate,
            channels,
            ?format,
            "microphone open"
        );

        self.rec = Some(Recording {
            _stream: stream,
            rx,
            failed,
            rate,
            meter: LevelMeter::new(rate),
            pcm: Vec::with_capacity(rate as usize * 15),
        });
        Ok(())
    }

    fn poll(&mut self) -> Result<Vec<Level>, AudioError> {
        let Some(rec) = &mut self.rec else {
            return Ok(Vec::new());
        };
        if rec.failed.load(Ordering::Relaxed) {
            return Err(AudioError::Disconnected("the input stream stopped".into()));
        }
        let new = rec.drain().to_vec();
        Ok(rec.meter.push(&new))
    }

    fn stop(&mut self) -> Vec<f32> {
        let Some(mut rec) = self.rec.take() else {
            return Vec::new();
        };
        rec.drain();
        let Recording { pcm, rate, .. } = rec;
        let (quietest, loudest) = frame_dbfs_range(&pcm, rate);
        tracing::debug!(
            quietest_dbfs = format!("{quietest:.1}"),
            loudest_dbfs = format!("{loudest:.1}"),
            "microphone level"
        );
        // The stream closed with `rec`.
        match to_16k(&pcm, rate) {
            Ok(out) => out,
            Err(e) => {
                tracing::error!("resampling failed: {e}");
                Vec::new()
            }
        }
    }
}

/// Opens an input stream of sample type `T`, downmixing to mono `f32`.
fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    mut tx: rtrb::Producer<f32>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                for frame in data.chunks_exact(channels) {
                    let sum: f32 = frame.iter().map(|&s| f32::from_sample(s)).sum();
                    // A full buffer means the runtime stalled: drop, never block
                    // the audio thread.
                    let _ = tx.push(sum / channels as f32);
                }
            },
            move |e| {
                tracing::error!("input stream error: {e}");
                failed.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| AudioError::Stream(e.to_string()))
}

/// The RMS of the quietest and the loudest full [`FRAME_MS`] frame, in dBFS:
/// the noise floor and the voice peak, for tuning the voice threshold.
fn frame_dbfs_range(pcm: &[f32], rate: u32) -> (f32, f32) {
    let frame = (rate as usize * FRAME_MS as usize / 1000).max(1);
    let (quietest, loudest) = pcm
        .chunks_exact(frame)
        .map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt())
        .fold((f32::MAX, 0.0f32), |(lo, hi), r| (lo.min(r), hi.max(r)));
    let db = |r: f32| 20.0 * r.clamp(1e-9, 1.0).log10();
    (db(quietest), db(loudest))
}

/// Resamples mono audio at `rate` to [`SAMPLE_RATE`].
fn to_16k(pcm: &[f32], rate: u32) -> Result<Vec<f32>, String> {
    if rate == SAMPLE_RATE || pcm.is_empty() {
        return Ok(pcm.to_vec());
    }
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        SAMPLE_RATE as usize,
        1024,
        1,
        FixedSync::Input,
    )
    .map_err(|e| e.to_string())?;
    let input = InterleavedSlice::new(pcm, 1, pcm.len()).map_err(|e| e.to_string())?;
    let output = resampler
        .process_all(&input, pcm.len(), None)
        .map_err(|e| e.to_string())?;
    Ok((0..output.frames())
        .map(|i| output.read_sample(0, i).unwrap_or(0.0))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k() {
        let tone: Vec<f32> = (0..48_000)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5)
            .collect();
        let out = to_16k(&tone, 48_000).unwrap();
        assert!(
            (out.len() as i64 - 16_000).abs() <= 2,
            "{} samples",
            out.len()
        );
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.45..0.55).contains(&peak), "peak {peak}");
    }

    #[test]
    fn leaves_16k_alone() {
        let pcm = vec![0.25; 100];
        assert_eq!(to_16k(&pcm, 16_000).unwrap(), pcm);
    }
}
