//! The Dettatura in the app: hotkey, Motore, microphone and Inserimento
//! wired to `parsel_core::runtime` (#23), configured by the settings (#26).
//!
//! Threads: the runtime owns the state and the microphone; the Motore loads
//! the model and transcribes on its own thread; the Inserimento pastes on
//! another. The global-shortcut handler only forwards key events.
//!
//! The model comes from model management (#27): the active one if it is
//! downloaded, else none, and the Motore reports "Modello non scaricato".

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use parsel_core::Transcriber;
use parsel_core::dictation::{Beep, Event, Indicator};
use parsel_core::engine::{self, Engine, LangId};
use parsel_core::insertion::InsertSettings;
use parsel_core::language::{LanguageGuard, LanguageIdentifier};
use parsel_core::runtime::{self, Config, Host, LoadError, Loader, Msg, Runtime};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::models::{self, EngineInfo};
use crate::sounds::Sounds;
use crate::tray::{self, MotoreStatus};
use crate::{hotkey, indicator, insert, window};
use parsel_core::mic::CpalSource;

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

/// Starts the Motore with `model` (`None`: not downloaded), the Inserimento
/// and the runtime with `config`.
pub fn start(
    app: &AppHandle,
    config: Config,
    model: Option<PathBuf>,
    unload_after: Option<Duration>,
) -> tauri::Result<()> {
    let (tx, rx) = mpsc::channel();
    app.manage(Inbox(tx.clone()));

    if model.is_none() {
        tray::set_status(app, MotoreStatus::NoModel);
    }
    let loader = AppLoader {
        app: app.clone(),
        init_error: None,
    };
    let motore = runtime::spawn_motore(loader, model, unload_after, tx.clone());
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
            Runtime::new(config, CpalSource::default(), host, motore, insert).run(rx);
        })?;
    Ok(())
}

fn send(app: &AppHandle, msg: Msg) {
    if let Some(inbox) = app.try_state::<Inbox>() {
        let _ = inbox.0.send(msg);
    }
}

/// Applies changed settings from the next Dettatura.
pub fn configure(app: &AppHandle, config: Config) {
    send(app, Msg::Configure(config));
}

/// Switches the Motore to `model` once the Dettatura in progress is over.
pub fn use_model(app: &AppHandle, model: Option<PathBuf>) {
    if model.is_none() {
        tray::set_status(app, MotoreStatus::NoModel);
    }
    send(app, Msg::UseModel(model));
}

/// Changes how long the model stays in memory without a Dettatura.
pub fn unload_after(app: &AppHandle, after: Option<Duration>) {
    send(app, Msg::UnloadAfter(after));
}

/// Registers the compute backends, then loads models, on the Motore thread:
/// CUDA's module and the model take a few seconds.
struct AppLoader {
    app: AppHandle,
    /// No backend could be registered: nothing will load.
    init_error: Option<String>,
}

impl Loader for AppLoader {
    fn init(&mut self) {
        if let Err(e) = engine::init_backends() {
            tracing::error!("no compute backend: {e}");
            self.init_error = Some(e.to_string());
            return;
        }
        let devices = engine::devices();
        for d in &devices {
            tracing::info!(
                kind = %d.kind,
                name = %d.name,
                memory_mb = d.memory_total / (1024 * 1024),
                "engine device: {}",
                d.description
            );
        }
        let nvidia = devices
            .iter()
            .any(|d| d.kind != "cpu" && d.description.to_ascii_lowercase().contains("nvidia"));
        let backend = engine::preferred_backend();
        tracing::info!(%backend, nvidia, "Motore backends registered");
        models::engine_started(&self.app, EngineInfo { backend, nvidia });
    }

    fn load(&mut self, model: &Path) -> Result<Box<dyn Transcriber>, LoadError> {
        tray::set_status(&self.app, MotoreStatus::Loading);
        if let Some(e) = &self.init_error {
            tray::set_status(&self.app, MotoreStatus::Failed);
            return Err(LoadError::Failed(format!("no compute backend: {e}")));
        }
        if !model.is_file() {
            tray::set_status(&self.app, MotoreStatus::NoModel);
            return Err(LoadError::Missing(model.to_owned()));
        }
        match Engine::load(model, None) {
            Ok(engine) => {
                models::engine_backend(&self.app, engine.backend());
                tray::set_status(
                    &self.app,
                    MotoreStatus::Ready {
                        backend: backend_label(engine.backend()).into(),
                        model: models::name_for(model),
                    },
                );
                let identifier = LazyLangId {
                    app: self.app.clone(),
                    loaded: None,
                    failed: false,
                };
                Ok(Box::new(LanguageGuard::new(
                    Box::new(engine),
                    Some(Box::new(identifier)),
                )))
            }
            Err(e) => {
                tray::set_status(&self.app, MotoreStatus::Failed);
                models::mark_corrupt(&self.app, model);
                Err(LoadError::Failed(e.to_string()))
            }
        }
    }
}

/// The language identifier of the safety net (#43), loaded the first time it
/// is needed: it is rarely needed, and may be downloaded after the model.
struct LazyLangId {
    app: AppHandle,
    loaded: Option<LangId>,
    /// The file did not load: not tried again until the model reloads.
    failed: bool,
}

impl LanguageIdentifier for LazyLangId {
    fn identify(&mut self, pcm: &[f32], allowed: &[String]) -> Option<String> {
        if self.loaded.is_none() && !self.failed {
            let Some(path) = models::langid_path(&self.app) else {
                tracing::info!("language identifier not downloaded yet");
                models::fetch_langid(&self.app);
                return None;
            };
            match LangId::load(&path) {
                Ok(l) => self.loaded = Some(l),
                Err(e) => {
                    tracing::warn!("language identifier not loaded: {e}");
                    self.failed = true;
                }
            }
        }
        self.loaded.as_mut()?.identify(pcm, allowed)
    }
}

pub fn backend_label(backend: engine::Backend) -> &'static str {
    match backend {
        engine::Backend::Cuda => "CUDA",
        engine::Backend::Vulkan => "Vulkan",
        engine::Backend::Metal => "Metal",
        engine::Backend::Cpu => "CPU",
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
        tracing::warn!("no model: opening the Modello section");
        window::show(&self.app, Some(window::Section::Model));
    }
}
