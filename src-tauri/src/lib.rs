//! Tauri shell around `parsel-core`: tray, windows, OS integration.

mod audio;
mod dictation;
mod insert;
mod logging;

use tauri::{
    App, AppHandle, Manager,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};
use tauri_specta::collect_commands;

const QUIT_ID: &str = "quit";

/// The app version, as declared in `tauri.conf.json`.
#[tauri::command]
#[specta::specta]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Commands exposed to the UI. Their TypeScript types are generated into
/// `ui/src/lib/bindings.ts` by the `export_bindings` test.
fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(collect_commands![app_version])
}

pub fn run() {
    let specta = specta_builder();

    tauri::Builder::default()
        // Must be the first plugin: a second launch exits before anything else runs.
        .plugin(tauri_plugin_single_instance::init(|_app, args, _cwd| {
            tracing::info!(?args, "second instance launched; keeping the running one");
        }))
        .plugin(dictation::shortcut_plugin())
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            logging::init(app.path().app_log_dir()?)?;
            tracing::info!(version = %app.package_info().version, "Parsel started");
            specta.mount_events(app);
            build_tray(app)?;
            dictation::start(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Parsel");
}

fn build_tray(app: &App) -> tauri::Result<()> {
    // Only "Esci" for now; the full menu and its translations come with the
    // settings window (#26).
    let quit = MenuItem::with_id(app, QUIT_ID, "Esci", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Parsel")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            if event.id() == QUIT_ID {
                tracing::info!("quit from tray");
                app.exit(0);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regenerates the UI bindings. CI fails if the committed file is stale.
    #[test]
    fn export_bindings() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/lib/bindings.ts");
        specta_builder()
            .export(specta_typescript::Typescript::default(), path)
            .expect("failed to export TypeScript bindings");
    }
}
