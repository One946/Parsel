//! The benchmark (#18, #28): every recorded clip through the Motore, for
//! each downloaded model and each backend that loads, as the app would run
//! it.
//!
//! - A clip first goes through the app's check ([`gate`]): one the app would
//!   discard as too short or silence is not transcribed, and counts as an
//!   empty transcript.
//! - Latency is "audio complete" to "text ready": one [`Transcriber::transcribe`]
//!   call, after 1 warm-up run, 3 runs per clip. The Inserimento is excluded.
//! - Every clip runs with the language on "Automatica", the app's default;
//!   the `mix-` clips also on "Italiano", to check #15's note on the language.
//!   "Automatica" goes through the app's safety net (#43), with Italian and
//!   English as the spoken languages.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use parsel_core::audio::{LevelMeter, SAMPLE_RATE};
use parsel_core::dictation::{Outcome, gate};
use parsel_core::engine::{self, Backend, DeviceInfo, Engine, LangId};
use parsel_core::language::{LanguageGuard, LanguageIdentifier};
use parsel_core::models::{self, CATALOG, LANGID, Model, OnDisk};
use parsel_core::settings;
use parsel_core::{TranscribeOptions, Transcriber};

use crate::report;
use crate::score;
use crate::set::{self, Clip, Kind};

/// Timed runs per clip, after one warm-up.
pub const RUNS: usize = 3;

pub struct Options {
    /// Catalog ids or names; empty for every downloaded model.
    pub models: Vec<String>,
    /// Empty for every GPU backend that is available (the CPU if none is).
    pub backends: Vec<Backend>,
    pub machine: Option<String>,
    pub models_dir: Option<PathBuf>,
}

/// The language setting a run uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// "Automatica": the model detects it.
    Auto,
    /// "Italiano".
    It,
}

impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Language::Auto => "Automatica",
            Language::It => "Italiano",
        }
    }

    fn options(self) -> TranscribeOptions {
        TranscribeOptions {
            language: (self == Language::It).then(|| "it".to_owned()),
            prompt: None,
            spoken: settings::DEFAULT_SPOKEN.iter().map(|&l| l.into()).collect(),
        }
    }
}

/// A recorded clip, loaded.
pub struct Recorded {
    pub clip: Clip,
    pub pcm: Vec<f32>,
    pub audio_ms: u64,
    /// What the app's check says: `None` if it goes to the Motore.
    pub gated: Option<Outcome>,
}

/// How one clip went in one configuration.
pub enum ClipOutcome {
    /// The app would not transcribe it.
    Gated(Outcome),
    Text {
        text: String,
        /// The timed runs, in milliseconds.
        ms: Vec<f64>,
    },
    Failed(String),
}

pub struct ClipResult {
    /// Index into [`Results::clips`].
    pub clip: usize,
    pub outcome: ClipOutcome,
}

impl ClipResult {
    /// The text the app would insert: empty if gated or failed.
    pub fn text(&self) -> &str {
        match &self.outcome {
            ClipOutcome::Text { text, .. } => text,
            _ => "",
        }
    }

    pub fn ms(&self) -> &[f64] {
        match &self.outcome {
            ClipOutcome::Text { ms, .. } => ms,
            _ => &[],
        }
    }
}

/// One model on one backend with one language setting.
pub struct ConfigResult {
    pub model: &'static Model,
    pub backend: Backend,
    pub language: Language,
    pub load_ms: f64,
    pub results: Vec<ClipResult>,
}

/// A model and backend that could not be measured.
pub struct Skipped {
    pub model: &'static Model,
    pub backend: Backend,
    pub reason: String,
}

pub struct Results {
    pub machine: String,
    pub devices: Vec<DeviceInfo>,
    pub clips: Vec<Recorded>,
    /// Ids of the clips with no recording.
    pub missing: Vec<String>,
    pub configs: Vec<ConfigResult>,
    pub skipped: Vec<Skipped>,
}

pub fn bench(opts: Options) -> ExitCode {
    match run(opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(opts: Options) -> Result<(), String> {
    let Some(audio_dir) = set::audio_dir().filter(|d| d.is_dir()) else {
        println!(
            "skipped: no reference audio. Set {} to the folder of the recordings \
             (see bench/README.md, `parsel-bench record`).",
            set::AUDIO_SET_VAR
        );
        return Ok(());
    };
    let mut clips = Vec::new();
    let mut missing = Vec::new();
    for clip in set::load(&set::clips_dir())? {
        let path = set::wav_path(&audio_dir, &clip);
        if !path.exists() {
            missing.push(clip.id);
            continue;
        }
        let pcm = set::read_wav(&path)?;
        let audio_ms = pcm.len() as u64 * 1000 / u64::from(SAMPLE_RATE);
        let voiced_ms = LevelMeter::new(SAMPLE_RATE)
            .push(&pcm)
            .iter()
            .filter(|l| l.voiced)
            .map(|l| l.ms)
            .sum();
        clips.push(Recorded {
            gated: gate(audio_ms, voiced_ms),
            clip,
            pcm,
            audio_ms,
        });
    }
    if clips.is_empty() {
        println!(
            "skipped: no recording in {}. Record the set with `parsel-bench record`.",
            audio_dir.display()
        );
        return Ok(());
    }
    if !missing.is_empty() {
        println!("not recorded, left out: {}", missing.join(", "));
    }

    engine::init_backends().map_err(|e| format!("no backend registered: {e}"))?;
    let devices = engine::devices();
    for d in &devices {
        println!("device: {} [{}] {}", d.name, d.kind, d.description);
    }
    let backends = if opts.backends.is_empty() {
        let gpus: Vec<Backend> = [Backend::Cuda, Backend::Metal, Backend::Vulkan]
            .into_iter()
            .filter(|&b| engine::backend_available(b))
            .collect();
        if gpus.is_empty() {
            vec![Backend::Cpu]
        } else {
            gpus
        }
    } else {
        opts.backends.clone()
    };
    let models_dir = opts.models_dir.clone().unwrap_or_else(default_models_dir);
    let models = pick_models(&opts.models, &models_dir)?;

    let mut results = Results {
        machine: opts.machine.unwrap_or_else(machine_name),
        devices,
        clips,
        missing,
        configs: Vec::new(),
        skipped: Vec::new(),
    };
    for &model in &models {
        for &backend in &backends {
            measure(&mut results, &models_dir, model, backend);
        }
    }

    let path = report::write(&results)?;
    println!("\nreport: {}", path.display());
    Ok(())
}

/// Loads `model` on `backend` and runs every clip.
fn measure(
    results: &mut Results,
    models_dir: &std::path::Path,
    model: &'static Model,
    backend: Backend,
) {
    println!("\n{} on {backend}", model.name);
    let skip = |results: &mut Results, reason: String| {
        println!("  skipped: {reason}");
        results.skipped.push(Skipped {
            model,
            backend,
            reason,
        });
    };
    if !engine::backend_available(backend) {
        return skip(results, "backend not available".into());
    }
    let t = Instant::now();
    let engine = match Engine::load(models::path(models_dir, model), Some(backend)) {
        Ok(e) => e,
        Err(e) => return skip(results, format!("load failed: {e}")),
    };
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    if engine.backend() != backend {
        return skip(
            results,
            format!("the engine bound {} instead", engine.backend()),
        );
    }
    println!("  loaded in {load_ms:.0} ms");
    let mut engine = LanguageGuard::new(Box::new(engine), lang_id(models_dir));

    for language in [Language::Auto, Language::It] {
        let mut config = ConfigResult {
            model,
            backend,
            language,
            load_ms,
            results: Vec::new(),
        };
        for (i, rec) in results.clips.iter().enumerate() {
            if language == Language::It && rec.clip.kind != Kind::Mix {
                continue;
            }
            let outcome = match rec.gated {
                Some(o) => ClipOutcome::Gated(o),
                None => transcribe(&mut engine, &rec.pcm, language),
            };
            let result = ClipResult { clip: i, outcome };
            println!("  {}", line(rec, language, &result));
            config.results.push(result);
        }
        results.configs.push(config);
    }
}

/// The safety net's language identifier, as in the app (#43), if it is
/// downloaded.
fn lang_id(models_dir: &std::path::Path) -> Option<Box<dyn LanguageIdentifier>> {
    if models::scan(models_dir, &LANGID) != OnDisk::Ready {
        println!(
            "  no {}: the safety net falls back to the first language",
            LANGID.name
        );
        return None;
    }
    match LangId::load(models::path(models_dir, &LANGID)) {
        Ok(l) => Some(Box::new(l)),
        Err(e) => {
            println!("  {} not loaded: {e}", LANGID.name);
            None
        }
    }
}

/// 1 warm-up run, then [`RUNS`] timed ones.
fn transcribe(engine: &mut dyn Transcriber, pcm: &[f32], language: Language) -> ClipOutcome {
    let options = language.options();
    if let Err(e) = engine.transcribe(pcm, &options) {
        return ClipOutcome::Failed(e.to_string());
    }
    let mut ms = Vec::with_capacity(RUNS);
    let mut text = String::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        match engine.transcribe(pcm, &options) {
            Ok(tr) => {
                ms.push(t.elapsed().as_secs_f64() * 1000.0);
                text = tr.text;
            }
            Err(e) => return ClipOutcome::Failed(e.to_string()),
        }
    }
    ClipOutcome::Text { text, ms }
}

/// The console line for one clip: the transcript goes here, not in the
/// report, which keeps only numbers.
fn line(rec: &Recorded, language: Language, r: &ClipResult) -> String {
    let head = format!(
        "{:<12} {:<10} {:>5.1} s",
        rec.clip.id,
        language.label(),
        rec.audio_ms as f64 / 1000.0
    );
    match &r.outcome {
        ClipOutcome::Gated(o) => format!("{head}  not transcribed: {o:?}"),
        ClipOutcome::Failed(e) => format!("{head}  FAILED: {e}"),
        ClipOutcome::Text { text, ms } => {
            let median = score::percentile(ms, 50.0).unwrap_or_default();
            let mut s = format!("{head}  {median:>6.0} ms");
            if rec.clip.kind != Kind::Edge {
                let wer = score::errors(&rec.clip.text, text)
                    .wer()
                    .unwrap_or_default();
                s += &format!("  WER {wer:>5.1}%");
            }
            if !rec.clip.terms.is_empty() {
                let hits = score::hits(&rec.clip.terms, text);
                s += &format!("  terms {hits}/{}", rec.clip.terms.len());
            }
            s + &format!("  | {text}")
        }
    }
}

/// The models to run: those named, else every one downloaded.
fn pick_models(wanted: &[String], dir: &std::path::Path) -> Result<Vec<&'static Model>, String> {
    let on_disk = |m: &Model| matches!(models::scan(dir, m), OnDisk::Ready | OnDisk::Unverified);
    if wanted.is_empty() {
        let found: Vec<_> = CATALOG.iter().filter(|m| on_disk(m)).collect();
        if found.is_empty() {
            return Err(format!(
                "no model downloaded in {}: download one in the app, or pass --models-dir",
                dir.display()
            ));
        }
        return Ok(found);
    }
    wanted
        .iter()
        .map(|w| {
            let m = CATALOG
                .iter()
                .find(|m| m.id == w || m.name.eq_ignore_ascii_case(w))
                .ok_or_else(|| {
                    let ids: Vec<_> = CATALOG.iter().map(|m| m.id).collect();
                    format!("no model {w}: one of {}", ids.join(", "))
                })?;
            if on_disk(m) {
                Ok(m)
            } else {
                Err(format!("{} is not in {}", m.file, dir.display()))
            }
        })
        .collect()
}

/// The app's models folder: `app_local_data_dir/models` for `dev.parsel.app`.
fn default_models_dir() -> PathBuf {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    base.unwrap_or_default()
        .join("dev.parsel.app")
        .join("models")
}

/// The machine's name, for the report's file name: `hostname` exists on all
/// three OSes.
fn machine_name() -> String {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "machine".into())
}
