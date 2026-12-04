//! The Dettatura in the app: hotkey, Motore, microphone and Inserimento
//! wired to `parsel_core::runtime` (#23), configured by the settings (#26).
//!
//! Threads: the runtime owns the state and the microphone; the Motore loads
//! the model and transcribes on its own thread; the Inserimento pastes on
//! another. The global-shortcut handler only forwards key events.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};

use parsel_core::Transcriber;
use parsel_core::dictation::{Beep, Event, Indicator};
use parsel_core::engine::{self, Engine};
use parsel_core::insertion::InsertSettings;
use parsel_core::runtime::{self, Config, Host, LoadError, Msg, Runtime};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::audio::CpalSource;
use crate::sounds::Sounds;
use crate::tray::{self, MotoreStatus};
use crate::{hotkey, indicator, insert, window};

/// Overrides the model path, until model management (#27).
const MODEL_ENV: &str = "PARSEL_MODEL";
/// The default model of #14, in the models folder of #14.
const MODEL_FILE: &str = "whisper-large-v3-turbo-Q8_0.gguf";

/// The runtime's inbox, for the shortcut handler and the settings.
struct Inbox(Sender<Msg>);

/// The global-shortcut plugin, forwarding the hotkey and `Esc` to the runtime.
pub fn shortcut_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event: ShortcutEvent| {
            tracing::debug!(hotkey = %shortcut, state = ?event.state(), "key event");
            let event = if hotkey::is_current(app, shortcut) {
                match event.state() {
                    ShortcutState::Pressed => Event::KeyDown,
                    ShortcutState::Released => Event::KeyUp,
                }
            } else if shortcut.key == Code::Escape && event.state() == ShortcutState::Pressed {
                Event::Esc
            } else {
                return;
            };
            if let Some(inbox) = app.try_state::<Inbox>() {
                let _ = inbox.0.send(Msg::Event(event));
            }
        })
        .build()
}

/// Starts the Motore, the Inserimento and the runtime with `config`.
pub fn start(app: &AppHandle, config: Config) -> tauri::Result<()> {
    let (tx, rx) = mpsc::channel();
    app.manage(Inbox(tx.clone()));

    let model = model_path(app)?;
    let loader = app.clone();
    let transcribe = runtime::spawn_transcriber(move || load_motore(&loader, &model), tx.clone());
    // The settings come with each text; these are only the starting ones.
    let insert = runtime::spawn_inserter(|| insert::inserimento(InsertSettings::default()), tx);

    let handle = app.clone();
    std::thread::Builder::new()
        .name("dettatura".into())
        .spawn(move || {
            // cpal streams are not `Send`: the microphone lives on this thread.
            let host = AppHost {
                app: handle,
                sounds: Sounds::start(),
            };
            Runtime::new(config, CpalSource::default(), host, transcribe, insert).run(rx);
        })?;
    Ok(())
}

/// Applies changed settings from the next Dettatura.
pub fn configure(app: &AppHandle, config: Config) {
    if let Some(inbox) = app.try_state::<Inbox>() {
        let _ = inbox.0.send(Msg::Configure(config));
    }
}

fn model_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    if let Some(path) = std::env::var_os(MODEL_ENV) {
        return Ok(path.into());
    }
    Ok(app
        .path()
        .app_local_data_dir()?
        .join("models")
        .join(MODEL_FILE))
}

/// Registers the compute backends and loads the model. Runs on the Motore
/// thread: CUDA's module and the model take a few seconds.
fn load_motore(app: &AppHandle, model: &Path) -> Result<Box<dyn Transcriber>, LoadError> {
    let result = try_load_motore(model);
    let status = match &result {
        Ok((_, status)) => status.clone(),
        Err(LoadError::Missing(_)) => MotoreStatus::NoModel,
        Err(LoadError::Failed(_)) => MotoreStatus::Failed,
    };
    tray::set_status(app, status);
    result.map(|(engine, _)| engine)
}

fn try_load_motore(model: &Path) -> Result<(Box<dyn Transcriber>, MotoreStatus), LoadError> {
    if let Err(e) = engine::init_backends() {
        return Err(LoadError::Failed(format!("no compute backend: {e}")));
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
    if !model.is_file() {
        return Err(LoadError::Missing(model.to_owned()));
    }
    let engine = Engine::load(model, None).map_err(|e| LoadError::Failed(e.to_string()))?;
    let status = MotoreStatus::Ready {
        backend: backend_label(engine.backend()).into(),
        model: model_label(model),
    };
    Ok((Box::new(engine), status))
}

fn backend_label(backend: engine::Backend) -> &'static str {
    match backend {
        engine::Backend::Cuda => "CUDA",
        engine::Backend::Vulkan => "Vulkan",
        engine::Backend::Metal => "Metal",
        engine::Backend::Cpu => "CPU",
    }
}

/// A short name for the tray: "whisper-large-v3-turbo-Q8_0.gguf" is
/// "turbo Q8_0". The catalog's names come with model management (#27).
fn model_label(model: &Path) -> String {
    let stem = model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let short = stem
        .trim_start_matches("whisper-")
        .trim_start_matches("large-v3-");
    match short.rsplit_once('-') {
        Some((name, quant)) => format!("{name} {quant}"),
        None => short.to_owned(),
    }
}

/// The app side of the runtime: `Esc`, the Indicatore, the beeps.
struct AppHost {
    app: AppHandle,
    sounds: Sounds,
}

impl Host for AppHost {
    fn capture_esc(&mut self, capture: bool) {
        let esc = Shortcut::new(None, Code::Escape);
        let shortcuts = self.app.global_shortcut();
        let result = if capture {
            shortcuts.register(esc)
        } else if shortcuts.is_registered(esc) {
            shortcuts.unregister(esc)
        } else {
            Ok(())
        };
        if let Err(e) = result {
            tracing::warn!(capture, "Esc shortcut: {e}");
        }
    }

    fn show_indicator(&mut self, indicator: Option<Indicator>) {
        match indicator {
            Some(i) => tracing::info!(indicator = ?i, "Indicatore"),
            None => tracing::info!("Indicatore hidden"),
        }
        indicator::show(&self.app, indicator);
    }

    fn beep(&mut self, beep: Beep) {
        tracing::debug!(?beep, "beep");
        self.sounds.beep(beep);
    }

    fn open_model_settings(&mut self) {
        tracing::warn!(
            "no model: put {MODEL_FILE} in the models folder or set {MODEL_ENV} \
             (model management comes with #27)"
        );
        window::show(&self.app, Some(window::Section::Model));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_labels_are_short() {
        assert_eq!(
            model_label(Path::new("m/whisper-large-v3-turbo-Q8_0.gguf")),
            "turbo Q8_0"
        );
        assert_eq!(
            model_label(Path::new("whisper-base-Q5_K_M.gguf")),
            "base Q5_K_M"
        );
        assert_eq!(model_label(Path::new("custom.gguf")), "custom");
    }
}
