//! The seam between the Dettatura and the Motore.
//!
//! The state machine (#22) and its tests only see this trait, so they can run
//! with a fake. The real implementation is [`crate::engine::Engine`], behind
//! the `engine` feature.

/// Turns recorded speech into text.
pub trait Transcriber {
    /// Transcribes `pcm`: 16 kHz mono samples in `[-1, 1]`.
    ///
    /// `language` is an ISO 639-1 code such as `"it"`, or `None` to let the
    /// model detect it.
    fn transcribe(
        &mut self,
        pcm: &[f32],
        language: Option<&str>,
    ) -> Result<Transcript, TranscribeError>;
}

/// The result of one transcription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    /// The text, trimmed.
    pub text: String,
    /// The language the model detected, if it was not given one.
    pub language: Option<String>,
}

/// Why a transcription failed.
#[derive(Debug, thiserror::Error)]
pub enum TranscribeError {
    /// The audio was rejected before running the model (e.g. empty).
    #[error("invalid audio: {0}")]
    InvalidAudio(String),
    /// The Motore itself failed.
    #[error("engine failed: {0}")]
    Engine(String),
}
