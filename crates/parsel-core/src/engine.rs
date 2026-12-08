//! The Motore: Whisper through `transcribe-cpp` (ADR 0001).
//!
//! Startup order matters, because the native device registry is process-global:
//!
//! 1. [`init_backends`] once, before anything else touches the engine. In a
//!    `dynamic-backends` build it loads the backend modules that sit next to
//!    the transcribe library. A module whose system dependencies are missing
//!    (no CUDA 12 runtime, no Vulkan loader) is skipped quietly.
//! 2. [`preferred_backend`] says which backend a model will use.
//! 3. [`Engine::load`] loads a model on that backend.

use std::path::Path;

use transcribe_cpp as tc;

use crate::language::LanguageIdentifier;
use crate::transcriber::{TranscribeError, TranscribeOptions, Transcriber, Transcript};

/// A compute backend the Motore can run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    Cuda,
    Vulkan,
    Metal,
    Cpu,
}

impl Backend {
    /// Lower-case name, as used in logs and settings.
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::Cuda => "cuda",
            Backend::Vulkan => "vulkan",
            Backend::Metal => "metal",
            Backend::Cpu => "cpu",
        }
    }

    /// From a backend name ("cuda") or a device name ("CUDA0", "Vulkan1"):
    /// a loaded model reports the latter.
    fn from_native(name: &str) -> Option<Self> {
        let name = name
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .to_ascii_lowercase();
        match name.as_str() {
            "cuda" => Some(Backend::Cuda),
            "vulkan" => Some(Backend::Vulkan),
            "metal" => Some(Backend::Metal),
            "cpu" => Some(Backend::Cpu),
            _ => None,
        }
    }

    fn to_native(self) -> tc::Backend {
        match self {
            Backend::Cuda => tc::Backend::Cuda,
            Backend::Vulkan => tc::Backend::Vulkan,
            Backend::Metal => tc::Backend::Metal,
            Backend::Cpu => tc::Backend::Cpu,
        }
    }
}

impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A device the engine registered, for logs and diagnostics.
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    /// Vendor kind as reported by the engine: "cpu", "cuda", "vulkan", ...
    pub kind: String,
    pub name: String,
    pub description: String,
    pub memory_total: u64,
}

/// Loads the backend modules and registers their devices. Call once, at
/// startup, before any other function of this module.
///
/// Also routes the native library's diagnostics into the `log` crate, which
/// the app forwards to its `tracing` log file.
pub fn init_backends() -> Result<(), tc::Error> {
    tc::init_logging();
    tc::init_backends_default()
}

/// Every device the engine registered.
pub fn devices() -> Vec<DeviceInfo> {
    tc::devices()
        .into_iter()
        .map(|d| DeviceInfo {
            kind: d.kind,
            name: d.name,
            description: d.description,
            memory_total: d.memory_total,
        })
        .collect()
}

/// Whether a backend has at least one usable device.
pub fn backend_available(backend: Backend) -> bool {
    tc::backend_available(backend.to_native())
}

/// The backend Parsel uses: CUDA if it loaded, then Metal, then Vulkan, then
/// CPU.
///
/// `transcribe-cpp`'s own `Backend::Auto` takes the first GPU that starts,
/// whatever its backend. On an NVIDIA card both CUDA and Vulkan register, and
/// CUDA is more than twice as fast on the reference GTX 1080 (#7), so the
/// order is fixed here instead.
pub fn preferred_backend() -> Backend {
    [Backend::Cuda, Backend::Metal, Backend::Vulkan]
        .into_iter()
        .find(|&b| backend_available(b))
        .unwrap_or(Backend::Cpu)
}

/// A loaded model, ready to transcribe.
pub struct Engine {
    session: tc::Session,
    backend: Backend,
}

impl Engine {
    /// Loads a GGUF model on `backend`, or on [`preferred_backend`] if `None`.
    pub fn load(path: impl AsRef<Path>, backend: Option<Backend>) -> Result<Self, tc::Error> {
        let requested = backend.unwrap_or_else(preferred_backend);
        let model = tc::Model::load_with(
            path.as_ref(),
            &tc::ModelOptions {
                backend: requested.to_native(),
                ..Default::default()
            },
        )?;
        let bound = model.backend();
        let backend = Backend::from_native(&bound).unwrap_or_else(|| {
            tracing::warn!(%bound, "engine bound an unexpected backend");
            requested
        });
        tracing::info!(
            path = %path.as_ref().display(),
            %backend,
            device = model.device().map(|d| d.description).unwrap_or_default(),
            "model loaded"
        );
        Ok(Self {
            session: model.session()?,
            backend,
        })
    }

    /// The backend the model is running on.
    pub fn backend(&self) -> Backend {
        self.backend
    }
}

impl Transcriber for Engine {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &TranscribeOptions,
    ) -> Result<Transcript, TranscribeError> {
        if pcm.is_empty() {
            return Err(TranscribeError::InvalidAudio("no samples".into()));
        }
        let options = tc::RunOptions {
            language: options.language.clone(),
            family: options.prompt.as_ref().map(|prompt| {
                tc::RunExtension::Whisper(tc::WhisperRunOptions {
                    initial_prompt: Some(prompt.clone()),
                    ..Default::default()
                })
            }),
            ..Default::default()
        };
        let result = self
            .session
            .run(pcm, &options)
            .map_err(|e| TranscribeError::Engine(e.to_string()))?;
        Ok(Transcript {
            text: result.text.trim().to_owned(),
            language: result.language,
        })
    }
}

/// The VoxLingua107 language identifier ([`crate::models::LANGID`]) for the
/// "Automatica" safety net (#43).
///
/// On the CPU: it runs only when Whisper's detection is implausible, takes
/// ~150 ms on the reference machine, and keeps the GPU's memory for Whisper.
pub struct LangId {
    session: tc::LangIdSession,
}

impl LangId {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, tc::Error> {
        let model = tc::Model::load_with(
            path.as_ref(),
            &tc::ModelOptions {
                backend: tc::Backend::Cpu,
                ..Default::default()
            },
        )?;
        tracing::info!(path = %path.as_ref().display(), "language identifier loaded");
        Ok(Self {
            session: model.langid_session()?,
        })
    }
}

impl LanguageIdentifier for LangId {
    fn identify(&mut self, pcm: &[f32], allowed: &[String]) -> Option<String> {
        if allowed.is_empty() {
            return None;
        }
        let options = tc::LangIdOptions {
            allowed: Some(allowed.to_vec()),
        };
        match self.session.run(pcm, &options) {
            Ok(result) => {
                let best = result.candidates.first()?;
                tracing::info!(
                    language = %best.code,
                    p = best.p,
                    allowed_mass = result.allowed_mass,
                    "language identified"
                );
                Some(best.code.clone())
            }
            Err(e) => {
                tracing::warn!("language not identified: {e}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Backend;

    #[test]
    fn backend_from_backend_or_device_name() {
        assert_eq!(Backend::from_native("cuda"), Some(Backend::Cuda));
        assert_eq!(Backend::from_native("CUDA0"), Some(Backend::Cuda));
        assert_eq!(Backend::from_native("Vulkan1"), Some(Backend::Vulkan));
        assert_eq!(Backend::from_native("MTL0"), None);
        assert_eq!(Backend::from_native("CPU"), Some(Backend::Cpu));
    }
}
