//! The results, as Markdown in `bench/results/<date>-<machine>.md`: numbers
//! only, no audio and no transcripts.

use std::fmt::Write as _;
use std::path::PathBuf;

use parsel_core::dictation::Outcome;
use parsel_core::engine::Backend;
use parsel_core::models;

use crate::run::{ClipOutcome, ConfigResult, Language, RUNS, Results};
use crate::score::{self, Errors};
use crate::set::Kind;

/// The latency criterion of #18: p95 under this, on the clips up to
/// [`CRITERION_CLIP_MS`], with the default model on CUDA.
const CRITERION_MS: f64 = 2000.0;
const CRITERION_CLIP_MS: u64 = 15_000;

pub fn results_dir() -> PathBuf {
    crate::set::repo_dir().join("bench").join("results")
}

/// Writes the report and returns its path. Never overwrites an earlier one.
pub fn write(results: &Results) -> Result<PathBuf, String> {
    let dir = results_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let stem = format!("{}-{}", today(), slug(&results.machine));
    let mut path = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.md"));
        n += 1;
    }
    std::fs::write(&path, render(results, &today()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

pub fn render(r: &Results, date: &str) -> String {
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(w, "# parsel-bench: {date}, {}\n", r.machine);
    let _ = writeln!(w, "- Commit: {}", commit());
    for d in &r.devices {
        let _ = writeln!(w, "- Device: {} [{}] {}", d.name, d.kind, d.description);
    }
    let _ = write!(w, "- Clips: {} recorded", r.clips.len());
    if r.missing.is_empty() {
        let _ = writeln!(w);
    } else {
        let _ = writeln!(w, ", not recorded: {}", r.missing.join(", "));
    }
    let _ = writeln!(
        w,
        "- Method: 1 warm-up and {RUNS} timed runs per clip. Latency is one \
         transcription, from \"audio complete\" to \"text ready\". WER and terms \
         after normalization (lower case, punctuation removed, spaces collapsed). \
         A clip the app would discard (too short, silence) counts as an empty \
         transcript.\n"
    );

    criterion(w, r);
    summary(w, r);
    languages(w, r);
    edge_cases(w, r);
    if !r.skipped.is_empty() {
        let _ = writeln!(w, "## Not measured\n");
        for k in &r.skipped {
            let _ = writeln!(w, "- {} on {}: {}", k.model.name, k.backend, k.reason);
        }
        let _ = writeln!(w);
    }
    per_clip(w, r);
    s
}

fn criterion(w: &mut String, r: &Results) {
    let _ = writeln!(w, "## Criterion\n");
    let default = models::find(models::DEFAULT).map_or("turbo Q8_0", |m| m.name);
    let _ = write!(
        w,
        "p95 < {:.0} s on the clips up to {} s, {default} on CUDA, Automatica: ",
        CRITERION_MS / 1000.0,
        CRITERION_CLIP_MS / 1000
    );
    let config = r.configs.iter().find(|c| {
        c.model.id == models::DEFAULT && c.backend == Backend::Cuda && c.language == Language::Auto
    });
    let ms = config.map(|c| latencies(r, c, Some(CRITERION_CLIP_MS)));
    match ms
        .as_deref()
        .and_then(|ms| score::percentile(ms, 95.0).map(|p| (p, ms.len())))
    {
        Some((p95, n)) => {
            let verdict = if p95 < CRITERION_MS { "PASS" } else { "FAIL" };
            let _ = writeln!(w, "**{verdict}**, p95 {p95:.0} ms over {n} runs.\n");
        }
        None => {
            let _ = writeln!(w, "not measured.\n");
        }
    }
}

fn summary(w: &mut String, r: &Results) {
    let _ = writeln!(w, "## Summary (Automatica)\n");
    let _ = writeln!(
        w,
        "| Model | Backend | Load | WER it | WER en | WER mix | Terms mix | Median | p95 | p95 ≤ {} s |",
        CRITERION_CLIP_MS / 1000
    );
    let _ = writeln!(w, "|---|---|--:|--:|--:|--:|--:|--:|--:|--:|");
    for c in r.configs.iter().filter(|c| c.language == Language::Auto) {
        let all = latencies(r, c, None);
        let short = latencies(r, c, Some(CRITERION_CLIP_MS));
        let _ = writeln!(
            w,
            "| {} | {} | {:.0} ms | {} | {} | {} | {} | {} | {} | {} |",
            c.model.name,
            c.backend,
            c.load_ms,
            pct(errors(r, c, Kind::It).wer()),
            pct(errors(r, c, Kind::En).wer()),
            pct(errors(r, c, Kind::Mix).wer()),
            terms(r, c),
            ms(score::percentile(&all, 50.0)),
            ms(score::percentile(&all, 95.0)),
            ms(score::percentile(&short, 95.0)),
        );
    }
    let _ = writeln!(w);
}

/// "Automatica" against "Italiano" on the `mix-` clips (#15).
fn languages(w: &mut String, r: &Results) {
    let _ = writeln!(w, "## Mixed clips: Automatica vs Italiano\n");
    let _ = writeln!(
        w,
        "| Model | Backend | WER Automatica | WER Italiano | Terms Automatica | Terms Italiano |"
    );
    let _ = writeln!(w, "|---|---|--:|--:|--:|--:|");
    for auto in r.configs.iter().filter(|c| c.language == Language::Auto) {
        let Some(it) = r.configs.iter().find(|c| {
            c.language == Language::It && c.model.id == auto.model.id && c.backend == auto.backend
        }) else {
            continue;
        };
        let _ = writeln!(
            w,
            "| {} | {} | {} | {} | {} | {} |",
            auto.model.name,
            auto.backend,
            pct(errors(r, auto, Kind::Mix).wer()),
            pct(errors(r, it, Kind::Mix).wer()),
            terms(r, auto),
            terms(r, it),
        );
    }
    let _ = writeln!(w);
}

/// The edge cases must insert nothing.
fn edge_cases(w: &mut String, r: &Results) {
    let _ = writeln!(w, "## Edge cases\n");
    let _ = writeln!(w, "| Clip | Model | Backend | Result |");
    let _ = writeln!(w, "|---|---|---|---|");
    for c in r.configs.iter().filter(|c| c.language == Language::Auto) {
        for res in &c.results {
            let rec = &r.clips[res.clip];
            if rec.clip.kind != Kind::Edge {
                continue;
            }
            let result = match &res.outcome {
                ClipOutcome::Gated(o) => format!("ok: discarded as {}", gated(*o)),
                ClipOutcome::Failed(e) => format!("failed: {e}"),
                // The app inserts any text that is not blank (#22), even a lone ".".
                ClipOutcome::Text { text, .. } if text.trim().is_empty() => {
                    "ok: no text".to_owned()
                }
                ClipOutcome::Text { text, .. } => format!(
                    "**text inserted: {} characters, {} words**",
                    text.trim().chars().count(),
                    score::words(text).len()
                ),
            };
            let _ = writeln!(
                w,
                "| {} | {} | {} | {result} |",
                rec.clip.id, c.model.name, c.backend
            );
        }
    }
    let _ = writeln!(w);
}

fn per_clip(w: &mut String, r: &Results) {
    let _ = writeln!(w, "## Per clip\n");
    for c in &r.configs {
        let _ = writeln!(
            w,
            "### {}, {}, {}\n",
            c.model.name,
            c.backend,
            c.language.label()
        );
        let _ = writeln!(w, "| Clip | Audio | WER | Terms | Median | Max |");
        let _ = writeln!(w, "|---|--:|--:|--:|--:|--:|");
        for res in &c.results {
            let rec = &r.clips[res.clip];
            let wer = match (&res.outcome, rec.clip.kind) {
                (_, Kind::Edge) => "—".to_owned(),
                (ClipOutcome::Gated(o), _) => format!(
                    "{} ({})",
                    pct(score::errors(&rec.clip.text, "").wer()),
                    gated(*o)
                ),
                (ClipOutcome::Failed(_), _) => "failed".to_owned(),
                (ClipOutcome::Text { text, .. }, _) => {
                    pct(score::errors(&rec.clip.text, text).wer())
                }
            };
            let terms = if rec.clip.terms.is_empty() {
                "—".to_owned()
            } else {
                format!(
                    "{}/{}",
                    score::hits(&rec.clip.terms, res.text()),
                    rec.clip.terms.len()
                )
            };
            let _ = writeln!(
                w,
                "| {} | {:.1} s | {wer} | {terms} | {} | {} |",
                rec.clip.id,
                rec.audio_ms as f64 / 1000.0,
                ms(score::percentile(res.ms(), 50.0)),
                ms(score::percentile(res.ms(), 100.0)),
            );
        }
        let _ = writeln!(w);
    }
}

/// The edits over the clips of `kind` in a configuration.
fn errors(r: &Results, c: &ConfigResult, kind: Kind) -> Errors {
    c.results
        .iter()
        .filter(|res| r.clips[res.clip].clip.kind == kind)
        .map(|res| score::errors(&r.clips[res.clip].clip.text, res.text()))
        .fold(Errors::default(), |a, b| a + b)
}

/// Terms hit over the `mix-` clips, as "hits/total (rate)".
fn terms(r: &Results, c: &ConfigResult) -> String {
    let (hits, total) = c
        .results
        .iter()
        .map(|res| (&r.clips[res.clip].clip, res.text()))
        .filter(|(clip, _)| clip.kind == Kind::Mix)
        .fold((0, 0), |(h, t), (clip, text)| {
            (h + score::hits(&clip.terms, text), t + clip.terms.len())
        });
    if total == 0 {
        "—".to_owned()
    } else {
        format!(
            "{hits}/{total} ({:.0} %)",
            100.0 * hits as f64 / total as f64
        )
    }
}

/// The timed runs of the spoken clips, those up to `max_clip_ms` if given.
fn latencies(r: &Results, c: &ConfigResult, max_clip_ms: Option<u64>) -> Vec<f64> {
    c.results
        .iter()
        .filter(|res| {
            let rec = &r.clips[res.clip];
            rec.clip.kind != Kind::Edge && max_clip_ms.is_none_or(|max| rec.audio_ms <= max)
        })
        .flat_map(|res| res.ms().iter().copied())
        .collect()
}

fn gated(o: Outcome) -> &'static str {
    match o {
        Outcome::TooShort => "too short",
        Outcome::Silence => "silence",
        _ => "other",
    }
}

fn pct(v: Option<f64>) -> String {
    v.map_or("—".to_owned(), |v| format!("{v:.1} %"))
}

fn ms(v: Option<f64>) -> String {
    v.map_or("—".to_owned(), |v| format!("{v:.0} ms"))
}

/// The short hash of HEAD, and whether the tree has changes.
fn commit() -> String {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    match git(&["rev-parse", "--short", "HEAD"]) {
        Some(hash) => match git(&["status", "--porcelain"]) {
            Some(changes) if !changes.is_empty() => format!("`{hash}`, with uncommitted changes"),
            _ => format!("`{hash}`"),
        },
        None => "unknown".to_owned(),
    }
}

/// Lower case letters, digits and dashes, for a file name.
fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').to_owned();
    if s.is_empty() { "machine".into() } else { s }
}

/// Today's date (UTC) as `YYYY-MM-DD`.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(20_791), (2026, 12, 4));
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("DESKTOP-AB12 CD"), "desktop-ab12-cd");
        assert_eq!(slug("--"), "machine");
    }
}
