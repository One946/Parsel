//! Parsel's platform-independent core.
//!
//! This crate holds the logic that does not need a UI: the Dettatura state
//! machine (#22) and the runtime that drives it (#23), the Motore (#21),
//! settings (#26) and model management (#27). It must not depend on Tauri,
//! so it can be tested without a window system.

pub mod audio;
pub mod dictation;
#[cfg(feature = "engine")]
pub mod engine;
pub mod inserter;
pub mod insertion;
pub mod language;
#[cfg(feature = "mic")]
pub mod mic;
pub mod models;
pub mod runtime;
pub mod settings;
pub mod transcriber;

pub use transcriber::{TranscribeError, TranscribeOptions, Transcriber, Transcript};
