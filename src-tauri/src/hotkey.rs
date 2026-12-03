//! The Dettatura hotkey: which one is registered, and changing it without
//! ever leaving the app without a working one (#15, #26).
//!
//! While the settings window captures a new key, the current hotkey is
//! unregistered, or the OS would swallow the key before the window sees it.
//! A new hotkey replaces the old one only once it registered; if it cannot
//! (another app holds it), the old one is registered again.

use std::str::FromStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};

/// Why a hotkey was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum HotkeyError {
    /// Not a key Parsel can register (or `Esc`, which cancels).
    Invalid,
    /// Another app holds it.
    Occupied,
}

struct Hotkey {
    current: Mutex<Shortcut>,
    /// [`Shortcut::id`] of `current`, for the key handler: it runs on the
    /// main thread, which registering waits on, so it must not lock.
    id: AtomicU32,
    /// The current hotkey is not registered: the last attempt failed.
    error: Mutex<Option<HotkeyError>>,
}

/// Parses a hotkey as written in the settings: a key code, optionally with
/// modifiers (`"Pause"`, `"Control+Shift+KeyD"`).
pub fn parse(hotkey: &str) -> Result<Shortcut, HotkeyError> {
    let shortcut = Shortcut::from_str(hotkey).map_err(|_| HotkeyError::Invalid)?;
    if shortcut.key == Code::Escape {
        return Err(HotkeyError::Invalid);
    }
    Ok(shortcut)
}

/// Registers `hotkey` at startup. Returns the hotkey actually in use: the
/// default if `hotkey` cannot be parsed.
pub fn init(app: &AppHandle, hotkey: &str) -> String {
    let (hotkey, shortcut) = match parse(hotkey) {
        Ok(s) => (hotkey.to_owned(), s),
        Err(_) => {
            let default = parsel_core::settings::DEFAULT_HOTKEY;
            tracing::warn!(hotkey, "not a valid hotkey: using {default}");
            (
                default.to_owned(),
                parse(default).expect("the default parses"),
            )
        }
    };
    let error = register(app, shortcut).err();
    app.manage(Hotkey {
        current: Mutex::new(shortcut),
        id: AtomicU32::new(shortcut.id()),
        error: Mutex::new(error),
    });
    hotkey
}

fn register(app: &AppHandle, shortcut: Shortcut) -> Result<(), HotkeyError> {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(shortcut) {
        return Ok(());
    }
    match shortcuts.register(shortcut) {
        Ok(()) => {
            tracing::info!(hotkey = %shortcut, "hotkey registered");
            Ok(())
        }
        // Not fatal: the tray still works, and the settings say so.
        Err(e) => {
            tracing::error!(hotkey = %shortcut, "hotkey unavailable: {e}");
            Err(HotkeyError::Occupied)
        }
    }
}

fn unregister(app: &AppHandle, shortcut: Shortcut) {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(shortcut)
        && let Err(e) = shortcuts.unregister(shortcut)
    {
        tracing::warn!(hotkey = %shortcut, "hotkey not unregistered: {e}");
    }
}

/// Whether `shortcut` is the Dettatura hotkey.
pub fn is_current(app: &AppHandle, shortcut: &Shortcut) -> bool {
    app.try_state::<Hotkey>()
        .is_some_and(|h| h.id.load(Ordering::Relaxed) == shortcut.id())
}

/// Why the current hotkey is not registered, if it is not.
pub fn error(app: &AppHandle) -> Option<HotkeyError> {
    *app.state::<Hotkey>().error.lock().unwrap()
}

/// The window captures a key: lets it through.
pub fn begin_capture(app: &AppHandle) {
    let state = app.state::<Hotkey>();
    let current = *state.current.lock().unwrap();
    unregister(app, current);
    tracing::debug!("hotkey capture started");
}

/// The capture ended without a new key: the current hotkey works again.
pub fn end_capture(app: &AppHandle) {
    let Some(state) = app.try_state::<Hotkey>() else {
        return;
    };
    let current = *state.current.lock().unwrap();
    *state.error.lock().unwrap() = register(app, current).err();
}

/// Makes `hotkey` the Dettatura hotkey. On failure the previous one stays.
pub fn replace(app: &AppHandle, hotkey: &str) -> Result<(), HotkeyError> {
    let state = app.state::<Hotkey>();
    let new = match parse(hotkey) {
        Ok(new) => new,
        Err(e) => {
            end_capture(app);
            return Err(e);
        }
    };
    let mut current = state.current.lock().unwrap();
    if new.id() == current.id() {
        drop(current);
        end_capture(app);
        return error(app).map_or(Ok(()), Err);
    }
    match register(app, new) {
        Ok(()) => {
            unregister(app, *current);
            *current = new;
            state.id.store(new.id(), Ordering::Relaxed);
            *state.error.lock().unwrap() = None;
            Ok(())
        }
        Err(e) => {
            let old = *current;
            drop(current);
            *state.error.lock().unwrap() = register(app, old).err();
            Err(e)
        }
    }
}
