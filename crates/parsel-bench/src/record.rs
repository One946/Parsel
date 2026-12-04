//! `record`: guides the recording of the reference set (#28). It shows each
//! sentence, records it with the app's own capture (`mic::CpalSource`, the
//! system's default microphone) and saves it as 16 kHz mono WAV in
//! `PARSEL_AUDIO_SET`.
//!
//! Without ids it records the clips that have no WAV yet; with ids, those
//! clips again.

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use parsel_core::audio::{AudioSource, LevelMeter, SAMPLE_RATE};
use parsel_core::dictation::{Outcome, gate};
use parsel_core::mic::CpalSource;

use crate::set::{self, Clip, Kind};

/// A spoken clip stops by itself after this long: the set's clips last 5–20 s.
const MAX_MS: u64 = 30_000;
const POLL: Duration = Duration::from_millis(50);

pub fn record(ids: &[String]) -> ExitCode {
    match run(ids) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(ids: &[String]) -> Result<(), String> {
    let Some(dir) = set::audio_dir() else {
        return Err(format!(
            "set {} to the folder for the recordings, outside the repo",
            set::AUDIO_SET_VAR
        ));
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let clips = set::load(&set::clips_dir())?;
    for id in ids {
        if !clips.iter().any(|c| &c.id == id) {
            return Err(format!("no clip {id}"));
        }
    }
    let todo: Vec<&Clip> = clips
        .iter()
        .filter(|c| {
            if ids.is_empty() {
                !set::wav_path(&dir, c).exists()
            } else {
                ids.contains(&c.id)
            }
        })
        .collect();
    if todo.is_empty() {
        println!(
            "All {} clips are recorded in {}. Name ids to record them again.",
            clips.len(),
            dir.display()
        );
        return Ok(());
    }

    let mut mic = CpalSource::default();
    if !mic.available() {
        return Err("no input device".into());
    }
    let lines = stdin_lines();
    println!(
        "{} clips to record into {}.\nEnter starts and stops a recording. Read at your normal pace, as when dictating.\n",
        todo.len(),
        dir.display()
    );

    for (i, clip) in todo.iter().enumerate() {
        loop {
            println!(
                "[{}/{}] {} ({})",
                i + 1,
                todo.len(),
                clip.id,
                clip.kind.label()
            );
            println!("\n    {}\n", clip.text);
            if prompt(&lines, "Enter to start, q to quit: ")? == "q" {
                return Ok(());
            }
            let pcm = capture(&mut mic, &lines, clip)?;
            let verdict = describe(&pcm, clip);
            println!("{verdict}");
            match prompt(&lines, "Enter to keep, r to redo, s to skip, q to quit: ")?.as_str() {
                "r" => continue,
                "s" => break,
                "q" => return Ok(()),
                _ => {
                    let path = set::wav_path(&dir, clip);
                    set::write_wav(&path, &pcm)?;
                    println!("saved {}\n", path.display());
                    break;
                }
            }
        }
    }
    println!("Done.");
    Ok(())
}

/// Records one clip: until Enter, or for the edge case's fixed length.
fn capture(
    mic: &mut CpalSource,
    lines: &mpsc::Receiver<String>,
    clip: &Clip,
) -> Result<Vec<f32>, String> {
    let limit = clip.fixed_ms.unwrap_or(MAX_MS);
    while lines.try_recv().is_ok() {} // a stray Enter must not stop it at once
    mic.start().map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        std::thread::sleep(POLL);
        mic.poll().map_err(|e| e.to_string())?;
        let ms = started.elapsed().as_millis() as u64;
        if clip.fixed_ms.is_some() {
            print!(
                "\r  recording {:.1} / {:.1} s",
                ms as f64 / 1000.0,
                limit as f64 / 1000.0
            );
        } else {
            print!("\r  recording {:.1} s, Enter to stop", ms as f64 / 1000.0);
        }
        let _ = std::io::stdout().flush();
        if ms >= limit || (clip.fixed_ms.is_none() && lines.try_recv().is_ok()) {
            break;
        }
    }
    println!();
    let mut pcm = mic.stop();
    if let Some(ms) = clip.fixed_ms {
        pcm.truncate((u64::from(SAMPLE_RATE) * ms / 1000) as usize);
    }
    Ok(pcm)
}

/// Length, level and what the app would do with it.
fn describe(pcm: &[f32], clip: &Clip) -> String {
    let audio_ms = pcm.len() as u64 * 1000 / u64::from(SAMPLE_RATE);
    let voiced_ms: u64 = LevelMeter::new(SAMPLE_RATE)
        .push(pcm)
        .iter()
        .filter(|l| l.voiced)
        .map(|l| l.ms)
        .sum();
    let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let peak_db = 20.0 * peak.clamp(1e-9, 1.0).log10();
    let mut out = format!(
        "  {:.1} s, {:.1} s voiced, peak {peak_db:.1} dBFS",
        audio_ms as f64 / 1000.0,
        voiced_ms as f64 / 1000.0
    );
    let gated = gate(audio_ms, voiced_ms);
    if clip.kind != Kind::Edge {
        match gated {
            Some(Outcome::TooShort) => out += "\n  WARNING: the app would discard it as too short",
            Some(_) => {
                out += "\n  WARNING: the app would discard it as silence: speak louder or closer"
            }
            None => {}
        }
        if !(5_000..=20_000).contains(&audio_ms) {
            out += "\n  NOTE: the set's clips last 5-20 s";
        }
        if peak_db > -1.0 {
            out += "\n  WARNING: clipping, lower the input gain";
        }
    }
    out
}

/// The lines typed on stdin, read on their own thread so a recording can
/// poll the microphone while waiting for Enter.
fn stdin_lines() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            if tx.send(line.trim().to_lowercase()).is_err() {
                break;
            }
        }
    });
    rx
}

fn prompt(lines: &mpsc::Receiver<String>, text: &str) -> Result<String, String> {
    print!("{text}");
    let _ = std::io::stdout().flush();
    lines.recv().map_err(|_| "stdin closed".to_owned())
}
