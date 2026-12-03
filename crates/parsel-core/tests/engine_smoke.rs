//! Smoke test of the Motore: transcribe whisper.cpp's `jfk.wav` (#21).
//!
//! Needs a model and the clip, given through the environment:
//!
//! - `PARSEL_SMOKE_MODEL`: a Whisper GGUF (CI uses base Q5_K_M).
//! - `PARSEL_SMOKE_AUDIO`: `jfk.wav` from whisper.cpp's `samples/`.
//! - `PARSEL_SMOKE_BACKEND` (optional): the backend the engine must pick, e.g.
//!   `cpu` on a CI runner with the CUDA module built in but no GPU.
//!
//! Without the first two it skips, unless `PARSEL_SMOKE_REQUIRED=1` (set in CI).

use parsel_core::engine::{self, Engine};
use parsel_core::{TranscribeOptions, Transcriber};

#[test]
fn transcribes_jfk() {
    let (Some(model), Some(audio)) = (
        std::env::var_os("PARSEL_SMOKE_MODEL"),
        std::env::var_os("PARSEL_SMOKE_AUDIO"),
    ) else {
        assert!(
            std::env::var_os("PARSEL_SMOKE_REQUIRED").is_none(),
            "PARSEL_SMOKE_REQUIRED is set but PARSEL_SMOKE_MODEL / PARSEL_SMOKE_AUDIO are not"
        );
        eprintln!("skipped: set PARSEL_SMOKE_MODEL and PARSEL_SMOKE_AUDIO to run");
        return;
    };

    engine::init_backends().expect("no backend registered");
    for d in engine::devices() {
        eprintln!("device: {} [{}] {}", d.name, d.kind, d.description);
    }

    let mut reader = hound::WavReader::open(&audio).expect("open audio");
    assert_eq!(reader.spec().sample_rate, 16_000);
    assert_eq!(reader.spec().channels, 1);
    let pcm: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| f32::from(s.unwrap()) / 32768.0)
        .collect();

    let mut engine = Engine::load(&model, None).expect("load model");
    eprintln!("backend: {}", engine.backend());
    if let Ok(expected) = std::env::var("PARSEL_SMOKE_BACKEND") {
        assert_eq!(engine.backend().as_str(), expected);
    }

    let transcript = engine
        .transcribe(
            &pcm,
            &TranscribeOptions {
                language: Some("en".into()),
                ..Default::default()
            },
        )
        .expect("transcribe");
    eprintln!("text: {}", transcript.text);
    assert!(
        transcript
            .text
            .to_lowercase()
            .contains("ask not what your country can do for you"),
        "unexpected transcript: {}",
        transcript.text
    );
}
