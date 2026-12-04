//! The reference audio set (#18, #28).
//!
//! The repo holds only the texts, in `bench/clips/`:
//!
//! - `<id>.txt`: the sentence to read, which is also the reference
//!   transcript. The id's prefix is its group: `it-`, `en-` or `mix-`
//!   (Italian with English technical terms).
//! - `<id>.terms.txt`, for `mix-` clips: the technical terms, one per line.
//!
//! The three edge cases (silence, a clip too short, background noise) have no
//! text: they are listed here. The recordings are personal voice data and stay
//! out of the repo, in the folder named by `PARSEL_AUDIO_SET`, as `<id>.wav`.

use std::path::{Path, PathBuf};

use parsel_core::audio::SAMPLE_RATE;

/// The environment variable naming the folder of the recordings.
pub const AUDIO_SET_VAR: &str = "PARSEL_AUDIO_SET";

/// What a clip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    It,
    En,
    Mix,
    /// No speech to transcribe: Parsel must not insert text.
    Edge,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::It => "it",
            Kind::En => "en",
            Kind::Mix => "mix",
            Kind::Edge => "edge",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: String,
    pub kind: Kind,
    /// The reference transcript; for an edge case, what to do when recording.
    pub text: String,
    /// `mix-` clips only.
    pub terms: Vec<String>,
    /// Edge cases only: the recording stops by itself after this long.
    pub fixed_ms: Option<u64>,
}

/// The edge cases: id, instructions for the recording, length.
const EDGE_CASES: &[(&str, &str, u64)] = &[
    ("edge-silence", "Stay silent, in a quiet room.", 5_000),
    (
        "edge-short",
        "Say \"sì\" as soon as the recording starts: it stops after 0.3 s, below the 0.5 s minimum.",
        300,
    ),
    (
        "edge-noise",
        "Do not speak: type on the keyboard, or record a fan or the street, for 8 s.",
        8_000,
    ),
];

/// The repository: two levels above this crate.
pub fn repo_dir() -> PathBuf {
    let krate = Path::new(env!("CARGO_MANIFEST_DIR"));
    krate.ancestors().nth(2).unwrap_or(krate).to_path_buf()
}

/// `bench/clips/` in the repo.
pub fn clips_dir() -> PathBuf {
    repo_dir().join("bench").join("clips")
}

/// Every clip: the spoken ones from `dir`, sorted by id, then the edge cases.
pub fn load(dir: &Path) -> Result<Vec<Clip>, String> {
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut clips = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".txt") else {
            continue;
        };
        if id.ends_with(".terms") {
            continue;
        }
        let kind = match id.split('-').next() {
            Some("it") => Kind::It,
            Some("en") => Kind::En,
            Some("mix") => Kind::Mix,
            _ => return Err(format!("{name}: the id must start with it-, en- or mix-")),
        };
        let text = read(&path)?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let terms = if kind == Kind::Mix {
            let terms: Vec<String> = read(&dir.join(format!("{id}.terms.txt")))?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            if terms.is_empty() {
                return Err(format!("{id}.terms.txt lists no terms"));
            }
            terms
        } else {
            Vec::new()
        };
        clips.push(Clip {
            id: id.to_owned(),
            kind,
            text,
            terms,
            fixed_ms: None,
        });
    }
    clips.sort_by(|a, b| a.id.cmp(&b.id));
    clips.extend(EDGE_CASES.iter().map(|&(id, text, ms)| Clip {
        id: id.to_owned(),
        kind: Kind::Edge,
        text: text.to_owned(),
        terms: Vec::new(),
        fixed_ms: Some(ms),
    }));
    Ok(clips)
}

/// The recordings' folder, from `PARSEL_AUDIO_SET`.
pub fn audio_dir() -> Option<PathBuf> {
    std::env::var_os(AUDIO_SET_VAR)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn wav_path(audio_dir: &Path, clip: &Clip) -> PathBuf {
    audio_dir.join(format!("{}.wav", clip.id))
}

fn spec() -> hound::WavSpec {
    hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    }
}

/// Reads a 16-bit mono 16 kHz WAV as samples in `[-1, 1]`.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let err = |e: hound::Error| format!("{}: {e}", path.display());
    let mut reader = hound::WavReader::open(path).map_err(err)?;
    if reader.spec() != spec() {
        return Err(format!(
            "{}: need 16-bit mono 16 kHz, got {:?}",
            path.display(),
            reader.spec()
        ));
    }
    reader
        .samples::<i16>()
        .map(|s| s.map(|s| f32::from(s) / 32768.0))
        .collect::<Result<_, _>>()
        .map_err(err)
}

/// Writes samples in `[-1, 1]` as a 16-bit mono 16 kHz WAV.
pub fn write_wav(path: &Path, pcm: &[f32]) -> Result<(), String> {
    let err = |e: hound::Error| format!("{}: {e}", path.display());
    let mut writer = hound::WavWriter::create(path, spec()).map_err(err)?;
    for &s in pcm {
        let s = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        writer.write_sample(s).map_err(err)?;
    }
    writer.finalize().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repo_set_has_30_clips_and_3_edge_cases() {
        let clips = load(&clips_dir()).unwrap();
        let count = |k: Kind| clips.iter().filter(|c| c.kind == k).count();
        assert_eq!(count(Kind::It), 10);
        assert_eq!(count(Kind::En), 10);
        assert_eq!(count(Kind::Mix), 10);
        assert_eq!(count(Kind::Edge), 3);
        for c in &clips {
            if c.kind == Kind::Mix {
                // every term is in its sentence, so a perfect transcript hits all
                assert_eq!(
                    crate::score::hits(&c.terms, &c.text),
                    c.terms.len(),
                    "{}: a term is not in the sentence",
                    c.id
                );
            }
        }
    }

    #[test]
    fn wav_round_trip() {
        let dir = std::env::temp_dir().join(format!("parsel-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clip.wav");
        let pcm = vec![0.0, 0.5, -0.5, 1.0];
        write_wav(&path, &pcm).unwrap();
        let back = read_wav(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        for (a, b) in pcm.iter().zip(&back) {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
    }
}
