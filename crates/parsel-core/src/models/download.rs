//! Downloading a model (#14, #27).
//!
//! - The bytes go to `<file>.part`. If one is there, the download resumes
//!   with an HTTP Range request; a server that answers 200 instead of 206
//!   sends the whole file, so it starts over.
//! - Before starting, the free space must cover what is left plus
//!   [`SPACE_MARGIN`].
//! - The SHA-256 is computed while downloading and compared at the end. On a
//!   mismatch the file is deleted and downloaded once more; a second mismatch
//!   is an error.
//! - Cancelling deletes the `.part`. Any other failure keeps it, for
//!   `Riprendi`.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::{Model, hash_file, hex, mark_verified, part_path, path};

/// Space left free besides the model.
pub const SPACE_MARGIN: u64 = 100 * 1024 * 1024;
/// A connection that sends nothing for this long has failed.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK: usize = 256 * 1024;

/// Why a download failed.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("not enough disk space: {needed} bytes needed, {available} available")]
    NoSpace { needed: u64, available: u64 },
    #[error("download failed: {0}")]
    Network(String),
    #[error("the server answered HTTP {0}")]
    Http(u16),
    #[error("the downloaded file does not match the catalog's SHA-256")]
    HashMismatch,
    #[error("download cancelled")]
    Cancelled,
    #[error("disk error: {0}")]
    Io(#[from] std::io::Error),
}

/// What the download asks of its caller.
pub trait Hooks {
    /// Checked between chunks: `true` stops the download and deletes the
    /// `.part`.
    fn cancelled(&self) -> bool {
        false
    }
    /// `done` of the model's bytes are on disk.
    fn progress(&mut self, done: u64) {
        let _ = done;
    }
    /// Free bytes on the disk of `dir`.
    fn free_space(&self, dir: &Path) -> std::io::Result<u64> {
        fs4::available_space(dir)
    }
}

/// No cancel, no progress, the real free space.
pub struct NoHooks;
impl Hooks for NoHooks {}

/// Downloads `model` from `url` into the models folder `dir`, resuming a
/// `.part` if there is one. On success the model is ready: verified, marker
/// written.
pub fn download(
    model: &Model,
    url: &str,
    dir: &Path,
    hooks: &mut dyn Hooks,
) -> Result<(), DownloadError> {
    std::fs::create_dir_all(dir)?;
    let part = part_path(dir, model);
    let mut have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have > model.size {
        std::fs::remove_file(&part)?;
        have = 0;
    }

    let needed = model.size - have + SPACE_MARGIN;
    let available = hooks.free_space(dir)?;
    if available < needed {
        return Err(DownloadError::NoSpace { needed, available });
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .user_agent(concat!("Parsel/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();

    let result = (|| {
        for attempt in 1..=2 {
            match fetch(&agent, model, url, &part, hooks) {
                Err(DownloadError::HashMismatch) if attempt == 1 => {
                    tracing::warn!(model = model.id, "SHA-256 mismatch: downloading again");
                    std::fs::remove_file(&part)?;
                }
                other => return other,
            }
        }
        unreachable!("the second attempt returns")
    })();
    match result {
        Ok(()) => {
            let file = path(dir, model);
            std::fs::rename(&part, &file)?;
            mark_verified(dir, model)?;
            tracing::info!(model = model.id, path = %file.display(), "model downloaded");
            Ok(())
        }
        Err(e) => {
            if matches!(e, DownloadError::Cancelled | DownloadError::HashMismatch) {
                let _ = std::fs::remove_file(&part);
            }
            Err(e)
        }
    }
}

/// One attempt: completes the `.part` and checks its hash.
fn fetch(
    agent: &ureq::Agent,
    model: &Model,
    url: &str,
    part: &Path,
    hooks: &mut dyn Hooks,
) -> Result<(), DownloadError> {
    let mut have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let mut hasher = Sha256::new();
    if have > 0 {
        // The hash covers the whole file: start with what is already there.
        hash_file(part, &mut hasher)?;
    }

    let mut body = None;
    if have < model.size {
        let mut request = agent.get(url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let response = request
            .call()
            .map_err(|e| DownloadError::Network(e.to_string()))?;
        match response.status().as_u16() {
            206 if have > 0 => {
                let range = response
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default();
                if !range.starts_with(&format!("bytes {have}-")) {
                    return Err(DownloadError::Network(format!(
                        "unexpected Content-Range \"{range}\" resuming from {have}"
                    )));
                }
                tracing::info!(model = model.id, from = have, "resuming the download");
            }
            200 => {
                if have > 0 {
                    tracing::info!(model = model.id, "the server ignored Range: starting over");
                }
                have = 0;
                hasher = Sha256::new();
            }
            status => return Err(DownloadError::Http(status)),
        }
        body = Some(response.into_body());
    }

    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(part)?;
    file.set_len(have)?;
    let mut file = std::io::BufWriter::with_capacity(CHUNK, file);
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(have))?;
    hooks.progress(have);

    if let Some(mut body) = body {
        let mut reader = body.as_reader();
        let mut buf = vec![0; CHUNK];
        loop {
            if hooks.cancelled() {
                return Err(DownloadError::Cancelled);
            }
            let n = reader
                .read(&mut buf)
                .map_err(|e| DownloadError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            if have + n as u64 > model.size {
                return Err(DownloadError::Network(
                    "the server sent too many bytes".into(),
                ));
            }
            file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            have += n as u64;
            hooks.progress(have);
        }
    }
    let file = file.into_inner().map_err(|e| e.into_error())?;
    file.sync_all()?;
    drop(file);

    if have < model.size {
        return Err(DownloadError::Network(format!(
            "the connection closed after {have} of {} bytes",
            model.size
        )));
    }
    if hex(&hasher.finalize()) != model.sha256 {
        return Err(DownloadError::HashMismatch);
    }
    Ok(())
}
