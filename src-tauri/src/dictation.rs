//! The Dettatura in the app: hotkey, Motore, microphone and Inserimento
//! wired to `parsel_core::runtime` (#23).
//!
//! Threads: the runtime owns the state and the microphone; the Motore loads
//! the model and transcribes on its own thread; the Inserimento pastes on
//! another. The global-shortcut handler only forwards key events.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};

use parsel_core::Transcriber;
use parsel_core::dictation::{Beep, Event, Indicator, Settings};
use parsel_core::engine::{self, Engine};
use parsel_core::runtime::{self, Host, LoadError, Msg, Runtime};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::audio::CpalSource;
use crate::insert;
use parsel_core::insertion::{InsertMode, InsertSettings};

/// The Dettatura hotkey (#6). Configurable with the settings (#26).
const HOTKEY: Code = Code::Pause;
/// Overrides the model path, until model management (#27).
const MODEL_ENV: &str = "PARSEL_MODEL";
/// Overrides the Inserimento mode (`paste`, `type`, `clipboard-only`), until
/// the settings (#26).
const INSERT_MODE_ENV: &str = "PARSEL_INSERT_MODE";
/// The default model of #14, in the models folder of #14.
const MODEL_FILE: &str = "whisper-large-v3-turbo-Q8_0.gguf";

/// The runtime's inbox, for the shortcut handler.
struct Inbox(Sender<Msg>);

/// The global-shortcut plugin, forwarding the hotkey and `Esc` to the runtime.
pub fn shortcut_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event: ShortcutEvent| {
            let event = match (shortcut.key, event.state()) {
                (HOTKEY, ShortcutState::Pressed) => Event::KeyDown,
                (HOTKEY, ShortcutState::Released) => Event::KeyUp,
                (Code::Escape, ShortcutState::Pressed) => Event::Esc,
                _ => return,
            };
            if let Some(inbox) = app.try_state::<Inbox>() {
                let _ = inbox.0.send(Msg::Event(event));
            }
        })
        .build()
}

/// Starts the Motore, the Inserimento and the runtime, then takes the hotkey.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let (tx, rx) = mpsc::channel();
    app.manage(Inbox(tx.clone()));

    let model = model_path(app)?;
    let transcribe = runtime::spawn_transcriber(move || load_motore(&model), None, tx.clone());
    let insert = runtime::spawn_inserter(|| insert::inserimento(insert_settings()), tx);

    let handle = app.clone();
    std::thread::Builder::new()
        .name("dettatura".into())
        .spawn(move || {
            // cpal streams are not `Send`: the microphone lives on this thread.
            let host = AppHost { app: handle };
            Runtime::new(
                Settings::default(),
                CpalSource::default(),
                host,
                transcribe,
                insert,
            )
            .run(rx);
        })?;

    let hotkey = Shortcut::new(None, HOTKEY);
    match app.global_shortcut().register(hotkey) {
        Ok(()) => tracing::info!(key = ?HOTKEY, "hotkey registered"),
        // Another app holds it. Not fatal: the tray still works, and the
        // settings will let the user pick another key (#26).
        Err(e) => tracing::error!(key = ?HOTKEY, "hotkey unavailable: {e}"),
    }
    Ok(())
}

/// The Inserimento settings: the defaults, with [`INSERT_MODE_ENV`].
fn insert_settings() -> InsertSettings {
    let mut settings = InsertSettings::default();
    if let Ok(mode) = std::env::var(INSERT_MODE_ENV) {
        settings.mode = match mode.as_str() {
            "type" => InsertMode::Type,
            "clipboard-only" => InsertMode::ClipboardOnly,
            _ => InsertMode::Paste,
        };
    }
    tracing::info!(?settings, "Inserimento");
    settings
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
fn load_motore(model: &Path) -> Result<Box<dyn Transcriber>, LoadError> {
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
    Ok(Box::new(engine))
}

/// The app side of the runtime. Until the Indicatore and the sounds (#25),
/// both are log lines.
struct AppHost {
    app: AppHandle,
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
    }

    fn beep(&mut self, beep: Beep) {
        tracing::info!(?beep, "beep");
    }

    fn open_model_settings(&mut self) {
        tracing::warn!(
            "no model: put {MODEL_FILE} in the models folder or set {MODEL_ENV} \
             (model management comes with #27)"
        );
    }
}
