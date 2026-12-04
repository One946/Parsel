//! The settings window (#15, #26). Created the first time it is opened;
//! closing it only hides it, and Parsel stays in the tray.

use parsel_core::settings::Lang;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use crate::{hotkey, i18n};

pub const LABEL: &str = "settings";
/// Tells an open window which section to show.
const SECTION_EVENT: &str = "show-section";

/// A sidebar section, as the UI names it.
#[derive(Debug, Clone, Copy)]
pub enum Section {
    Model,
}

impl Section {
    fn as_str(self) -> &'static str {
        match self {
            Section::Model => "model",
        }
    }
}

/// Opens the settings window on `section`, or where it was (Dettatura the
/// first time).
pub fn show(app: &AppHandle, section: Option<Section>) {
    if let Some(window) = app.get_webview_window(LABEL) {
        if let Some(section) = section {
            let _ = window.emit_to(LABEL, SECTION_EVENT, section.as_str());
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    // The section rides in the URL's fragment: the page is not listening yet.
    let page = match section {
        Some(s) => format!("index.html#{}", s.as_str()),
        None => "index.html".into(),
    };
    let lang = crate::settings::lang(app);
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
        .title(i18n::texts(lang).window_title)
        .inner_size(760.0, 560.0)
        .min_inner_size(640.0, 460.0)
        .center()
        .focused(true)
        .build();
    match built {
        Ok(_) => tracing::info!("settings window opened"),
        Err(e) => tracing::error!("settings window failed to open: {e}"),
    }
}

pub fn set_lang(app: &AppHandle, lang: Lang) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_title(i18n::texts(lang).window_title);
    }
}

/// Closing the window hides it. A hotkey capture left open is cancelled, and
/// closing it ends the first run, as `Fatto` does.
pub fn on_event(window: &Window, event: &WindowEvent) {
    if window.label() != LABEL {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let _ = window.hide();
        hotkey::end_capture(window.app_handle());
        crate::settings::complete_onboarding(window.app_handle());
    }
}
