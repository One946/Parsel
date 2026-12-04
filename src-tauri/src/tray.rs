//! The tray icon and its menu (#15):
//!
//! ```text
//! Pronto · CUDA · turbo Q8_0        (disabled, information only)
//! ─────────────
//! Impostazioni…
//! Esci
//! ```
//!
//! A left click on the icon opens the settings window. While a model
//! downloads, the tooltip shows its progress (#14).

use std::sync::Mutex;

use parsel_core::settings::Lang;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry};

use crate::{i18n, window};

const SETTINGS_ID: &str = "settings";
const QUIT_ID: &str = "quit";

/// What the Motore is doing, for the status line.
#[derive(Debug, Clone)]
pub enum MotoreStatus {
    Loading,
    Ready {
        /// "CUDA", "Vulkan", "Metal", "CPU".
        backend: String,
        /// A short model name, e.g. "turbo Q8_0".
        model: String,
    },
    NoModel,
    Failed,
}

struct Tray {
    status_item: MenuItem<Wry>,
    settings_item: MenuItem<Wry>,
    quit_item: MenuItem<Wry>,
    state: Mutex<(Lang, MotoreStatus)>,
}

pub fn build(app: &App, lang: Lang) -> tauri::Result<()> {
    let t = i18n::texts(lang);
    let status_item = MenuItem::new(app, t.loading, false, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, SETTINGS_ID, t.settings, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, QUIT_ID, t.quit, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&status_item, &separator, &settings_item, &quit_item])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Parsel")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id() == QUIT_ID {
                tracing::info!("quit from tray");
                app.exit(0);
            } else if event.id() == SETTINGS_ID {
                window::show(app, None);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show(tray.app_handle(), None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    app.manage(Tray {
        status_item,
        settings_item,
        quit_item,
        state: Mutex::new((lang, MotoreStatus::Loading)),
    });
    Ok(())
}

pub fn set_status(app: &AppHandle, status: MotoreStatus) {
    update(app, |state| state.1 = status);
}

/// Shows a download's progress in the tooltip: (model, percent, bytes per
/// second). `None` puts back the plain one.
pub fn set_download(app: &AppHandle, progress: Option<(&str, u32, f64)>) {
    let Some(icon) = app.tray_by_id("main") else {
        return;
    };
    let text = match progress {
        Some((model, percent, speed)) => {
            let lang = app
                .try_state::<Tray>()
                .map(|t| t.state.lock().unwrap().0)
                .unwrap_or(Lang::En);
            format!(
                "Parsel — {} {model}: {percent}% · {:.1} MB/s",
                i18n::texts(lang).downloading,
                speed / 1_000_000.0
            )
        }
        None => "Parsel".to_owned(),
    };
    if let Err(e) = icon.set_tooltip(Some(text)) {
        tracing::debug!("tray tooltip not updated: {e}");
    }
}

pub fn set_lang(app: &AppHandle, lang: Lang) {
    update(app, |state| state.0 = lang);
}

fn update(app: &AppHandle, change: impl FnOnce(&mut (Lang, MotoreStatus))) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let (lang, status) = {
        let mut state = tray.state.lock().unwrap();
        change(&mut state);
        state.clone()
    };
    let t = i18n::texts(lang);
    let line = match &status {
        MotoreStatus::Loading => t.loading.to_owned(),
        MotoreStatus::Ready { backend, model } => format!("{} · {backend} · {model}", t.ready),
        MotoreStatus::NoModel => t.no_model.to_owned(),
        MotoreStatus::Failed => t.engine_failed.to_owned(),
    };
    let result = tray
        .status_item
        .set_text(line)
        .and_then(|()| tray.settings_item.set_text(t.settings))
        .and_then(|()| tray.quit_item.set_text(t.quit));
    if let Err(e) = result {
        tracing::warn!("tray menu not updated: {e}");
    }
}
