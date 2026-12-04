//! `parsel-bench`: checks and benchmarks run by hand or in CI (#18).
//!
//! ```text
//! cargo run -p parsel-bench -- verify-catalog
//! ```
//!
//! `verify-catalog` checks every entry of the model catalog (#14) against
//! Hugging Face, without downloading the files: the pinned URL answers, and
//! the API's tree at the pinned revision lists the file with the catalog's
//! size and SHA-256. CI runs it weekly and when the catalog changes: a
//! failure means a `handy-computer` repo moved or vanished, the signal #14
//! set for revisiting the choice of using their files.

use std::collections::HashMap;
use std::process::ExitCode;
use std::time::Duration;

use parsel_core::models::{CATALOG, Model};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("verify-catalog") => verify_catalog(),
        _ => {
            eprintln!("usage: parsel-bench verify-catalog");
            ExitCode::from(2)
        }
    }
}

/// One file of the API's tree listing.
#[derive(serde::Deserialize)]
struct Entry {
    path: String,
    size: u64,
    lfs: Option<Lfs>,
}

#[derive(serde::Deserialize)]
struct Lfs {
    oid: String,
    size: u64,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(concat!("parsel-bench/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn verify_catalog() -> ExitCode {
    let agent = agent();
    let mut trees: HashMap<(&str, &str), Result<Vec<Entry>, String>> = HashMap::new();
    let mut failures = 0;
    for model in CATALOG {
        let tree = trees
            .entry((model.repo, model.revision))
            .or_insert_with(|| tree(&agent, model));
        let problems = check(&agent, model, tree);
        if problems.is_empty() {
            println!(
                "ok    {} ({} @ {})",
                model.id,
                model.file,
                &model.revision[..8]
            );
        } else {
            failures += 1;
            for p in problems {
                println!("FAIL  {}: {p}", model.id);
            }
        }
    }
    if failures == 0 {
        println!("catalog verified: {} models", CATALOG.len());
        ExitCode::SUCCESS
    } else {
        println!("{failures} of {} models failed", CATALOG.len());
        ExitCode::FAILURE
    }
}

/// The files of `model`'s repository at its pinned revision.
fn tree(agent: &ureq::Agent, model: &Model) -> Result<Vec<Entry>, String> {
    let url = format!(
        "https://huggingface.co/api/models/{}/tree/{}",
        model.repo, model.revision
    );
    let body = agent
        .get(&url)
        .call()
        .map_err(|e| format!("{url}: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("{url}: {e}"))?;
    serde_json::from_str(&body).map_err(|e| format!("{url}: {e}"))
}

fn check(agent: &ureq::Agent, model: &Model, tree: &Result<Vec<Entry>, String>) -> Vec<String> {
    let mut problems = Vec::new();
    match tree {
        Err(e) => problems.push(format!("tree not readable: {e}")),
        Ok(entries) => match entries.iter().find(|e| e.path == model.file) {
            None => problems.push(format!("{} is not in the tree", model.file)),
            Some(entry) => {
                if entry.size != model.size {
                    problems.push(format!("size {} != catalog {}", entry.size, model.size));
                }
                match &entry.lfs {
                    None => problems.push("not an LFS file: no SHA-256".into()),
                    Some(lfs) => {
                        if lfs.oid != model.sha256 {
                            problems
                                .push(format!("SHA-256 {} != catalog {}", lfs.oid, model.sha256));
                        }
                        if lfs.size != model.size {
                            problems
                                .push(format!("LFS size {} != catalog {}", lfs.size, model.size));
                        }
                    }
                }
            }
        },
    }
    // The download URL itself, without the body.
    match agent.head(model.url()).call() {
        Ok(r) if r.status().is_success() => {}
        Ok(r) => problems.push(format!("{} answered {}", model.url(), r.status())),
        Err(e) => problems.push(format!("{}: {e}", model.url())),
    }
    problems
}
