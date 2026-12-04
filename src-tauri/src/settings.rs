//! The settings in the app: `settings.toml` loaded at startup, and the
//! commands the settings window uses (#26). A change is saved and applied at
//! once: to the Dettatura runtime, the Motore's model (#27), login autostart,
//! the tray, the window.

use std::path::PathBuf;
use std::sync::Mutex;

use parsel_core::settings::{self, Lang, Settings};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt;

use crate::hotkey::{self, HotkeyError};
use crate::{dictation, i18n, models, tray, window};

const REPO_URL: &str = "https://github.com/One946/Parsel";

pub struct Store {
    path: PathBuf,
    settings: Mutex<Settings>,
    /// Where an unreadable `settings.toml` was moved at startup, until the
    /// user dismisses the notice.
    backup: Mutex<Option<PathBuf>>,
}

/// Loads `settings.toml` from the app's config folder. Writes it if it was
/// missing or had invalid values, so the file shows every key.
pub fn load(app: &AppHandle) -> tauri::Result<Settings> {
    let path = app.path().app_config_dir()?.join(settings::FILE_NAME);
    let loaded = settings::load(&path);
    tracing::info!(path = %path.display(), existed = loaded.existed, "settings loaded");
    if !loaded.existed || !loaded.warnings.is_empty() || loaded.backup.is_some() {
        save_to(&path, &loaded.settings);
    }
    let s = loaded.settings.clone();
    app.manage(Store {
        path,
        settings: Mutex::new(loaded.settings),
        backup: Mutex::new(loaded.backup),
    });
    Ok(s)
}

/// Whether startup moved an unreadable file aside: the window must say so.
pub fn has_notice(app: &AppHandle) -> bool {
    app.state::<Store>().backup.lock().unwrap().is_some()
}

/// The settings now.
pub fn current(app: &AppHandle) -> Settings {
    app.state::<Store>().settings.lock().unwrap().clone()
}

/// Makes catalog model `id` the active one; the Motore follows.
pub fn set_active_model(app: &AppHandle, id: &str) {
    update(app, |s| s.model.active = id.to_owned());
}

/// Ends the first run (`Fatto`, or the window closed): the welcome box goes
/// away, and Parsel starts at login if its box was left ticked (#15, #16).
pub fn complete_onboarding(app: &AppHandle) {
    let s = current(app);
    if s.general.onboarding_done {
        return;
    }
    update(app, |s| s.general.onboarding_done = true);
    set_autostart(app, s.general.autostart);
    tracing::info!(autostart = s.general.autostart, "onboarding done");
}

/// Registers Parsel to start at login, or removes it. Never during the first
/// run: only once it is over.
fn set_autostart(app: &AppHandle, enabled: bool) {
    let launcher = app.autolaunch();
    if launcher.is_enabled().ok() == Some(enabled) {
        return;
    }
    let result = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    match result {
        Ok(()) => tracing::info!(enabled, "login autostart set"),
        Err(e) => tracing::error!(enabled, "login autostart not set: {e}"),
    }
}

/// Sets the hotkey actually registered at startup, if it differs.
pub fn fix_hotkey(app: &AppHandle, hotkey: String) {
    update(app, |s| s.dictation.hotkey = hotkey);
}

fn save_to(path: &std::path::Path, settings: &Settings) -> Option<String> {
    settings::save(path, settings)
        .inspect_err(|e| tracing::error!(path = %path.display(), "settings not saved: {e}"))
        .err()
        .map(|e| e.to_string())
}

/// Changes the settings, saves them and applies what changed. Returns the
/// save error, if any: the change applies anyway.
fn update(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Option<String> {
    let store = app.state::<Store>();
    let (old, new) = {
        let mut current = store.settings.lock().unwrap();
        let old = current.clone();
        change(&mut current);
        (old, current.clone())
    };
    if old == new {
        return None;
    }
    let error = save_to(&store.path, &new);
    apply(app, &old, &new);
    error
}

fn apply(app: &AppHandle, old: &Settings, new: &Settings) {
    let config = new.runtime_config();
    if config != old.runtime_config() {
        dictation::configure(app, config);
    }
    if new.model.active != old.model.active {
        tracing::info!(model = %new.model.active, "active model changed");
        dictation::use_model(app, models::ready_path(app, &new.model.active));
        models::emit(app);
    }
    if new.model.unload_after != old.model.unload_after {
        dictation::unload_after(app, new.model.unload_after.duration());
    }
    if new.general.autostart != old.general.autostart && new.general.onboarding_done {
        set_autostart(app, new.general.autostart);
    }
    if new.general.ui_language != old.general.ui_language {
        let lang = i18n::resolve(new.general.ui_language);
        tray::set_lang(app, lang);
        window::set_lang(app, lang);
    }
}

/// The interface language now.
pub fn lang(app: &AppHandle) -> Lang {
    let setting = app
        .try_state::<Store>()
        .map(|s| s.settings.lock().unwrap().general.ui_language)
        .unwrap_or_default();
    i18n::resolve(setting)
}

/// Which OS the window runs on: the paste presets and key names differ.
#[derive(Debug, Clone, Copy, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Macos,
    Linux,
}

/// Everything the settings window shows.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct SettingsView {
    pub settings: Settings,
    pub defaults: Settings,
    /// The interface language, resolved.
    pub lang: Lang,
    pub os: Os,
    /// Whisper's languages, as ISO 639-1 codes.
    pub languages: Vec<String>,
    /// Why the hotkey in the settings is not working, if it is not.
    pub hotkey_error: Option<HotkeyError>,
    /// The unreadable settings file was moved here and the defaults apply.
    pub backup: Option<String>,
    /// The last save failed: the settings apply until Parsel quits.
    pub save_error: Option<String>,
}

fn view(app: &AppHandle, save_error: Option<String>) -> SettingsView {
    let store = app.state::<Store>();
    let settings = store.settings.lock().unwrap().clone();
    let os = if cfg!(target_os = "windows") {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Macos
    } else {
        Os::Linux
    };
    SettingsView {
        lang: i18n::resolve(settings.general.ui_language),
        defaults: settings.reset(),
        settings,
        os,
        languages: settings::LANGUAGES.iter().map(|&l| l.to_owned()).collect(),
        hotkey_error: hotkey::error(app),
        backup: store
            .backup
            .lock()
            .unwrap()
            .as_ref()
            .map(|p| p.display().to_string()),
        save_error,
    }
}

#[tauri::command]
#[specta::specta]
pub fn get_settings(app: AppHandle) -> SettingsView {
    view(&app, None)
}

/// Saves and applies `settings`. The hotkey is not taken from here: it
/// changes with [`set_hotkey`].
#[tauri::command]
#[specta::specta]
pub fn save_settings(app: AppHandle, settings: Settings) -> SettingsView {
    let error = update(&app, |s| {
        let hotkey = std::mem::take(&mut s.dictation.hotkey);
        *s = settings;
        s.dictation.hotkey = hotkey;
    });
    view(&app, error)
}

/// "Ripristina impostazioni": the defaults, but the active model and the
/// onboarding. The default hotkey only if it can be registered.
#[tauri::command]
#[specta::specta]
pub fn reset_settings(app: AppHandle) -> SettingsView {
    let defaults = app.state::<Store>().settings.lock().unwrap().reset();
    let hotkey_ok = hotkey::replace(&app, &defaults.dictation.hotkey).is_ok();
    let error = update(&app, |s| {
        let hotkey = std::mem::take(&mut s.dictation.hotkey);
        *s = defaults;
        if !hotkey_ok {
            s.dictation.hotkey = hotkey;
        }
    });
    tracing::info!(hotkey_ok, "settings reset");
    view(&app, error)
}

/// The window starts (`true`) or stops capturing a new hotkey.
#[tauri::command]
#[specta::specta]
pub fn capture_hotkey(app: AppHandle, active: bool) {
    if active {
        hotkey::begin_capture(&app);
    } else {
        hotkey::end_capture(&app);
    }
}

/// Makes `hotkey` the Dettatura hotkey, ending the capture. On error the
/// previous hotkey stays.
#[tauri::command]
#[specta::specta]
pub fn set_hotkey(app: AppHandle, hotkey: String) -> Result<SettingsView, HotkeyError> {
    hotkey::replace(&app, &hotkey)?;
    let error = update(&app, |s| s.dictation.hotkey = hotkey);
    Ok(view(&app, error))
}

/// The input devices, by name.
#[tauri::command]
#[specta::specta]
pub async fn list_microphones() -> Vec<String> {
    parsel_core::mic::microphones()
}

/// `Fatto` in the welcome box.
#[tauri::command]
#[specta::specta]
pub fn finish_onboarding(app: AppHandle) -> SettingsView {
    complete_onboarding(&app);
    view(&app, None)
}

/// Hides the notice about the unreadable settings file.
#[tauri::command]
#[specta::specta]
pub fn dismiss_notice(app: AppHandle) {
    *app.state::<Store>().backup.lock().unwrap() = None;
}

/// Opens the log folder in the file manager.
#[tauri::command]
#[specta::specta]
pub fn open_logs(app: AppHandle) -> Result<(), String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Opens Parsel's repository in the browser.
#[tauri::command]
#[specta::specta]
pub fn open_repo(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(REPO_URL, None::<&str>)
        .map_err(|e| e.to_string())
}
