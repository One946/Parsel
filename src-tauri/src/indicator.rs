//! The Indicatore (#6, #25): a pill at the bottom centre of the screen with
//! the mouse, above the taskbar, showing what the Dettatura is doing.
//!
//! Its webview is resident and hidden (#5): built at startup, so showing it
//! costs no load. It never takes the focus (#7: `focusable(false)`, clicks go
//! through). Hidden, the page renders nothing, so no animation keeps WebView2
//! busy (#7: 12 % of a core otherwise).
//!
//! The runtime calls [`show`] from its own thread; the window work runs on the
//! main thread, so the Dettatura never waits on it.

use parsel_core::dictation::{ErrorKind, Indicator, Outcome};
use parsel_core::settings::Lang;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow};
use tauri_specta::Event;

pub const LABEL: &str = "indicator";
/// The window, in logical pixels: wide enough for the longest text. The pill
/// sits at its bottom centre; the rest is transparent and lets clicks through.
const WIDTH: f64 = 520.0;
const HEIGHT: f64 = 56.0;
/// Between the window's bottom edge and the taskbar, in logical pixels.
const MARGIN: f64 = 12.0;

/// What the Indicatore shows. The page picks the text in its language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum IndicatorView {
    /// Recording. The page counts the seconds from the first `listening`.
    Listening {
        latched: bool,
        seconds_left: Option<u32>,
    },
    Transcribing,
    WaitingForEngine,
    Inserted,
    Copied,
    Cancelled,
    TooShort,
    Silence,
    Error {
        error: IndicatorError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum IndicatorError {
    ModelMissing,
    NoMicrophone,
    MicUnplugged,
    EngineFailed,
    InsertFailed,
}

/// Sent to the Indicatore's page: `view` is `None` when it hides.
#[derive(Debug, Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct IndicatorUpdate {
    pub view: Option<IndicatorView>,
    pub lang: Lang,
    /// The OS's paste shortcut, for the Fallback appunti.
    pub paste_hint: String,
}

impl From<Indicator> for IndicatorView {
    fn from(indicator: Indicator) -> Self {
        match indicator {
            Indicator::Listening {
                latched,
                seconds_left,
            } => IndicatorView::Listening {
                latched,
                seconds_left,
            },
            Indicator::Transcribing => IndicatorView::Transcribing,
            Indicator::WaitingForEngine => IndicatorView::WaitingForEngine,
            Indicator::Outcome(o) => match o {
                Outcome::Inserted => IndicatorView::Inserted,
                Outcome::Copied => IndicatorView::Copied,
                Outcome::Cancelled => IndicatorView::Cancelled,
                Outcome::TooShort => IndicatorView::TooShort,
                Outcome::Silence => IndicatorView::Silence,
                Outcome::Error(e) => IndicatorView::Error {
                    error: match e {
                        ErrorKind::ModelMissing => IndicatorError::ModelMissing,
                        ErrorKind::NoMicrophone => IndicatorError::NoMicrophone,
                        ErrorKind::MicUnplugged => IndicatorError::MicUnplugged,
                        ErrorKind::EngineFailed => IndicatorError::EngineFailed,
                        ErrorKind::InsertFailed => IndicatorError::InsertFailed,
                    },
                },
            },
        }
    }
}

/// Builds the hidden Indicatore. Without it Parsel still works: the
/// Dettatura shows nothing.
pub fn build(app: &AppHandle) {
    let builder =
        tauri::WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("indicator.html".into()))
            .title("Parsel")
            .inner_size(WIDTH, HEIGHT)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible_on_all_workspaces(true)
            .focused(false)
            .focusable(false)
            .visible(false);
    // On macOS a transparent window needs the private API: settled in #30.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.transparent(true);
    match builder.build() {
        Ok(window) => {
            if let Err(e) = window.set_ignore_cursor_events(true) {
                tracing::warn!("Indicatore: clicks not let through: {e}");
            }
            tracing::info!("Indicatore ready");
        }
        Err(e) => tracing::error!("Indicatore failed to build: {e}"),
    }
}

/// Shows `indicator`, or hides the Indicatore with `None`. Returns at once.
pub fn show(app: &AppHandle, indicator: Option<Indicator>) {
    let handle = app.clone();
    let view = indicator.map(IndicatorView::from);
    if let Err(e) = app.run_on_main_thread(move || update(&handle, view)) {
        tracing::warn!("Indicatore: {e}");
    }
}

fn update(app: &AppHandle, view: Option<IndicatorView>) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let message = IndicatorUpdate {
        view,
        lang: crate::settings::lang(app),
        paste_hint: paste_hint().into(),
    };
    // The page renders before the window appears, and clears before it hides.
    if let Err(e) = message.emit_to(app, LABEL) {
        tracing::warn!("Indicatore: {e}");
    }
    let result = if view.is_some() {
        // Placed when it appears, not at each update: it stays put while shown.
        if !window.is_visible().unwrap_or(false) {
            place(app, &window);
        }
        window.show()
    } else {
        window.hide()
    };
    if let Err(e) = result {
        tracing::warn!("Indicatore: {e}");
    }
}

fn paste_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘V"
    } else {
        "Ctrl+V"
    }
}

/// Moves the window to the screen with the mouse, else the primary one.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|c| app.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let (x, y, w, h) = frame(
        (area.position.x, area.position.y),
        (area.size.width, area.size.height),
        scale,
    );
    let at = PhysicalPosition::new(x, y);
    // Moving to a screen with another scale may resize the window: position,
    // size, then position again.
    let _ = window.set_position(at);
    let _ = window.set_size(PhysicalSize::new(w, h));
    let _ = window.set_position(at);
}

/// The window's position and size in physical pixels, centred at the bottom
/// of the work area (the screen without the taskbar).
fn frame(origin: (i32, i32), size: (u32, u32), scale: f64) -> (i32, i32, u32, u32) {
    let w = (WIDTH * scale).round() as u32;
    let h = (HEIGHT * scale).round() as u32;
    let margin = (MARGIN * scale).round() as i32;
    let x = origin.0 + (size.0 as i32 - w as i32) / 2;
    let y = origin.1 + size.1 as i32 - h as i32 - margin;
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_at_the_bottom_centre_of_the_work_area() {
        // 1920x1080 with a 48 px taskbar, at 100 %.
        assert_eq!(frame((0, 0), (1920, 1032), 1.0), (700, 964, 520, 56));
        // A second screen on the right, at 150 %.
        assert_eq!(
            frame((1920, 0), (2560, 1392), 1.5),
            (1920 + 890, 1392 - 84 - 18, 780, 84)
        );
    }

    #[test]
    fn errors_reach_the_page() {
        let view = IndicatorView::from(Indicator::Outcome(Outcome::Error(ErrorKind::NoMicrophone)));
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            serde_json::json!({ "kind": "error", "error": "no-microphone" })
        );
        let view = IndicatorView::from(Indicator::Listening {
            latched: true,
            seconds_left: Some(4),
        });
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            serde_json::json!({ "kind": "listening", "latched": true, "seconds_left": 4 })
        );
    }
}
