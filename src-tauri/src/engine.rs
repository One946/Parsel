//! Starts the Motore's backends at launch.
//!
//! Only registers the backends and logs what is available; loading a model
//! comes with model management (#27).

use parsel_core::engine;

/// Registers the backend modules and logs the devices and the backend a model
/// would use. Runs on its own thread: loading the CUDA module takes a moment,
/// and nothing else touches the engine yet.
pub fn start() {
    std::thread::Builder::new()
        .name("engine-init".into())
        .spawn(|| {
            if let Err(e) = engine::init_backends() {
                tracing::error!("engine: no compute backend registered: {e}");
                return;
            }
            for d in engine::devices() {
                tracing::info!(
                    kind = %d.kind,
                    name = %d.name,
                    memory_mb = d.memory_total / (1024 * 1024),
                    "engine device: {}",
                    d.description
                );
            }
            tracing::info!(backend = %engine::preferred_backend(), "engine ready");
        })
        .expect("spawn engine-init thread");
}
