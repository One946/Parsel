//! The seam between the Dettatura and the microphone.
//!
//! The real source (cpal + rubato + rtrb) is `mic::CpalSource` (feature `mic`); the runtime and
//! its tests only see [`AudioSource`]. [`LevelMeter`] turns raw samples into
//! the [`Level`]s the state machine uses to tell voice from silence.

use crate::dictation::Millis;

/// The sample rate the Motore expects: Whisper works on 16 kHz mono.
pub const SAMPLE_RATE: u32 = 16_000;

/// The microphone.
pub trait AudioSource {
    /// Whether an input device is there to record from.
    fn available(&mut self) -> bool;
    /// Opens the microphone and starts capturing.
    fn start(&mut self) -> Result<(), AudioError>;
    /// The audio captured since the last call, as voice levels.
    ///
    /// Fails if the device went away while recording.
    fn poll(&mut self) -> Result<Vec<Level>, AudioError>;
    /// Records from the device named `device` from the next [`AudioSource::start`],
    /// or from the system's default with `None`. A device that is gone falls
    /// back to the default.
    fn select(&mut self, _device: Option<String>) {}
    /// Stops capturing and returns the whole recording: [`SAMPLE_RATE`] mono
    /// samples in `[-1, 1]`.
    fn stop(&mut self) -> Vec<f32>;
}

/// One frame of captured audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub ms: Millis,
    /// Loud enough to be speech.
    pub voiced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("no input device")]
    NoDevice,
    #[error("input device disconnected: {0}")]
    Disconnected(String),
    #[error("audio stream failed: {0}")]
    Stream(String),
}

/// Length of one [`Level`] frame.
pub const FRAME_MS: Millis = 30;

/// RMS above which a frame counts as voiced: -50 dBFS. A quiet room on a
/// laptop microphone sits around -55 dBFS or below; a headset microphone at
/// normal gain peaks around -33 dBFS on speech, so -40 missed most of a short
/// phrase.
pub const VOICE_RMS: f32 = 0.003;

/// Splits a stream of mono samples into [`FRAME_MS`] frames and tells which
/// are voiced. Samples that do not fill a frame wait for the next push.
#[derive(Debug, Clone)]
pub struct LevelMeter {
    frame_len: usize,
    sum_sq: f32,
    count: usize,
}

impl LevelMeter {
    /// A meter for mono audio at `sample_rate` Hz.
    pub fn new(sample_rate: u32) -> Self {
        let frame_len = (sample_rate as usize * FRAME_MS as usize / 1000).max(1);
        Self {
            frame_len,
            sum_sq: 0.0,
            count: 0,
        }
    }

    /// Adds `samples` and returns the frames they completed.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Level> {
        let mut levels = Vec::new();
        for &s in samples {
            self.sum_sq += s * s;
            self.count += 1;
            if self.count == self.frame_len {
                let rms = (self.sum_sq / self.count as f32).sqrt();
                levels.push(Level {
                    ms: FRAME_MS,
                    voiced: rms >= VOICE_RMS,
                });
                self.sum_sq = 0.0;
                self.count = 0;
            }
        }
        levels
    }

    /// Drops a partial frame, before a new recording.
    pub fn reset(&mut self) {
        self.sum_sq = 0.0;
        self.count = 0;
    }
}
