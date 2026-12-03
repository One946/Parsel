//! File logging with `tracing`.
//!
//! Logs go to the OS log directory for the app (`app_log_dir`), one file per
//! day, keeping the last week. `RUST_LOG` overrides the default level. Debug
//! builds also log to stderr.

use std::path::PathBuf;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

const DEFAULT_FILTER: &str =
    "info,parsel=debug,parsel_lib=debug,parsel_core=debug,parsel_win32=debug";
const KEEP_DAYS: usize = 7;

pub fn init(dir: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&dir)?;
    // Blocking writer on purpose: log volume is tiny, and `app.exit` would
    // otherwise drop lines still buffered in a background worker.
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("parsel")
        .filename_suffix("log")
        .max_log_files(KEEP_DAYS)
        .build(&dir)?;

    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let stderr = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_ansi(false).with_writer(file))
        .with(stderr)
        .try_init()?;

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        default_hook(info);
    }));

    tracing::debug!(dir = %dir.display(), "logging to file");
    Ok(())
}
