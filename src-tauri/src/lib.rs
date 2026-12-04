//! Tauri shell around `parsel-core`: tray, windows, OS integration.

mod audio;
mod dictation;
mod hotkey;
mod i18n;
mod indicator;
mod insert;
mod logging;
mod models;
mod settings;
mod sounds;
mod tray;
mod window;

use tauri::{AppHandle, Manager};
use tauri_specta::{collect_commands, collect_events};

/// The app version, as declared in `tauri.conf.json`.
#[tauri::command]
#[specta::specta]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Commands exposed to the UI. Their TypeScript types are generated into
/// `ui/src/lib/bindings.ts` by the `export_bindings` test.
fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .events(collect_events![
            indicator::IndicatorUpdate,
            models::ModelsView
        ])
        .commands(collect_commands![
            app_version,
            settings::get_settings,
            settings::save_settings,
            settings::reset_settings,
            settings::capture_hotkey,
            settings::set_hotkey,
            settings::list_microphones,
            settings::dismiss_notice,
            settings::finish_onboarding,
            models::get_models,
            models::download_model,
            models::cancel_download,
            models::delete_model,
            models::use_model,
            models::open_models_folder,
            settings::open_logs,
            settings::open_repo,
        ])
}

pub fn run() {
    let specta = specta_builder();

    tauri::Builder::default()
        // Must be the first plugin: a second launch exits before anything else runs.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            tracing::info!(?args, "second instance launched: opening the settings");
            window::show(app, None);
        }))
        .plugin(dictation::shortcut_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(specta.invoke_handler())
        .on_window_event(window::on_event)
        .setup(move |app| {
            logging::init(app.path().app_log_dir()?)?;
            tracing::info!(version = %app.package_info().version, "Parsel started");
            specta.mount_events(app);

            let handle = app.handle();
            let mut config = settings::load(handle)?;
            let hotkey = hotkey::init(handle, &config.dictation.hotkey);
            if hotkey != config.dictation.hotkey {
                settings::fix_hotkey(handle, hotkey.clone());
                config.dictation.hotkey = hotkey;
            }
            tray::build(app, i18n::resolve(config.general.ui_language))?;
            indicator::build(handle);
            models::init(handle)?;
            dictation::start(
                handle,
                config.runtime_config(),
                models::ready_path(handle, &config.model.active),
                config.model.unload_after.duration(),
            )?;
            models::check_files(handle);
            if !config.general.onboarding_done {
                // The first run: the welcome box, on Modello (#15).
                window::show(handle, Some(window::Section::Model));
            } else if settings::has_notice(handle) {
                // The defaults replaced an unreadable file: say so.
                window::show(handle, None);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Parsel");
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
