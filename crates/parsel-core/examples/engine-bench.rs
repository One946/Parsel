//! Measures the Motore's latency on one clip (#21). `parsel-bench` (#28) will
//! replace it with the full reference set.
//!
//!     cargo run --release -p parsel-core --features cuda,vulkan,dynamic-backends \
//!         --example engine-bench -- <model.gguf> <clip.wav> [cuda|vulkan|metal|cpu] [runs]
//!
//! The clip must be 16-bit mono 16 kHz WAV. One warm-up run is not counted.

use std::time::Instant;

use parsel_core::engine::{self, Backend, Engine};
use parsel_core::{TranscribeOptions, Transcriber};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: engine-bench <model.gguf> <clip.wav> [backend] [runs]";
    let model = args.next().ok_or(usage)?;
    let clip = args.next().ok_or(usage)?;
    let backend = match args.next().as_deref() {
        None | Some("auto") => None,
        Some("cuda") => Some(Backend::Cuda),
        Some("vulkan") => Some(Backend::Vulkan),
        Some("metal") => Some(Backend::Metal),
        Some("cpu") => Some(Backend::Cpu),
        Some(other) => return Err(format!("unknown backend {other}").into()),
    };
    let runs: usize = args.next().map(|s| s.parse()).transpose()?.unwrap_or(5);

    engine::init_backends()?;
    for d in engine::devices() {
        println!("device: {} [{}] {}", d.name, d.kind, d.description);
    }
    println!("preferred backend: {}", engine::preferred_backend());

    let pcm = read_wav(&clip)?;
    let audio_s = pcm.len() as f32 / 16_000.0;

    let t = Instant::now();
    let mut engine = Engine::load(&model, backend)?;
    println!(
        "loaded on {} in {} ms",
        engine.backend(),
        t.elapsed().as_millis()
    );

    let warmup = engine.transcribe(&pcm, &TranscribeOptions::default())?;
    println!("text: {}", warmup.text);

    let mut ms: Vec<u128> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            engine
                .transcribe(&pcm, &TranscribeOptions::default())
                .map(|_| t.elapsed().as_millis())
        })
        .collect::<Result<_, _>>()?;
    ms.sort_unstable();
    println!(
        "{audio_s:.1} s of audio on {}, {runs} runs: min {} ms, median {} ms, max {} ms",
        engine.backend(),
        ms[0],
        ms[ms.len() / 2],
        ms[ms.len() - 1]
    );
    Ok(())
}

fn read_wav(path: &str) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_rate != 16_000 || spec.bits_per_sample != 16 {
        return Err(format!("{path}: need 16-bit mono 16 kHz, got {spec:?}").into());
    }
    Ok(reader
        .samples::<i16>()
        .map(|s| s.map(|s| f32::from(s) / 32768.0))
        .collect::<Result<_, _>>()?)
}
