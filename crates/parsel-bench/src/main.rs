//! `parsel-bench`: Parsel's benchmarks and maintenance checks (#18, #28).
//!
//! ```text
//! cargo run --release -p parsel-bench [-- run options]
//! cargo run --release -p parsel-bench -- record [<clip id>...]
//! cargo run -p parsel-bench -- verify-catalog
//! ```
//!
//! See `bench/README.md` for the reference set and how to record it.

mod catalog;
mod record;
mod report;
mod run;
mod score;
mod set;

use std::path::PathBuf;
use std::process::ExitCode;

use parsel_core::engine::Backend;

const USAGE: &str = "\
usage:
  parsel-bench [run] [--model <id|name>]... [--backend cuda|vulkan|metal|cpu]...
               [--machine <name>] [--models-dir <dir>]
      Quality and latency on the reference set in PARSEL_AUDIO_SET. By default
      every downloaded model on every GPU backend that loads.
  parsel-bench record [<clip id>...]
      Records the clips that have no WAV yet, or the ones named, again.
  parsel-bench verify-catalog
      Checks the model catalog against Hugging Face.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("verify-catalog") if args.len() == 1 => return catalog::verify(),
        Some("record") => return record::record(&args[1..]),
        Some("run") => parse_run(&args[1..]),
        None => parse_run(&[]),
        Some(a) if a.starts_with("--") && a != "--help" => parse_run(&args),
        _ => Err(String::new()),
    };
    match result {
        Ok(opts) => run::bench(opts),
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}\n");
            }
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn parse_run(args: &[String]) -> Result<run::Options, String> {
    let mut opts = run::Options {
        models: Vec::new(),
        backends: Vec::new(),
        machine: None,
        models_dir: None,
    };
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--model" => opts.models.push(value()?),
            "--backend" => opts.backends.push(match value()?.as_str() {
                "cuda" => Backend::Cuda,
                "vulkan" => Backend::Vulkan,
                "metal" => Backend::Metal,
                "cpu" => Backend::Cpu,
                other => return Err(format!("unknown backend {other}")),
            }),
            "--machine" => opts.machine = Some(value()?),
            "--models-dir" => opts.models_dir = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(opts)
}
