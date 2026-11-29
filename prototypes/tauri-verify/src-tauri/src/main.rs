//! Throwaway prototype for "Verifica Tauri" (One946/Parsel#7).
//! Default mode: tray + hidden Indicatore; hold Ctrl+Alt+F9 to show it (push-to-talk shape).
//! `--cycle N`: after 3 s, show/hide the Indicatore N times and log whether the foreground
//! window changed. Log goes to `tauri-verify.log` in the current directory.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs::OpenOptions,
    io::Write,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
static T0: Mutex<Option<Instant>> = Mutex::new(None);

fn log(msg: impl AsRef<str>) {
    let t = T0.lock().unwrap().get_or_insert_with(Instant::now).elapsed().as_millis();
    let line = format!("{t:>8} ms  {}\n", msg.as_ref());
    if let Some(f) = LOG.lock().unwrap().as_mut() {
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
    print!("{line}");
}

#[cfg(windows)]
fn foreground() -> (isize, String) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    unsafe {
        let h = GetForegroundWindow();
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
        (h as isize, String::from_utf16_lossy(&buf[..n.max(0) as usize]))
    }
}
#[cfg(not(windows))]
fn foreground() -> (isize, String) {
    (0, String::new())
}

fn indicator_hwnd(w: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        w.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = w;
        0
    }
}

fn place(w: &WebviewWindow) {
    if let Ok(Some(m)) = w.primary_monitor() {
        let (s, sz) = (m.scale_factor(), m.size());
        let (ww, wh) = ((220.0 * s) as i32, (56.0 * s) as i32);
        let _ = w.set_position(PhysicalPosition::new(
            (sz.width as i32 - ww) / 2,
            sz.height as i32 - wh - (90.0 * s) as i32,
        ));
    }
}

fn show_checked(app: &AppHandle, tag: &str) {
    let w = app.get_webview_window("indicator").unwrap();
    let before = foreground();
    let _ = w.show();
    thread::sleep(Duration::from_millis(120));
    let after = foreground();
    let ind = indicator_hwnd(&w);
    let ok = before.0 == after.0 && after.0 != ind;
    log(format!(
        "{tag} SHOW fg_before={:#x} '{}' fg_after={:#x} '{}' indicator={:#x} -> {}",
        before.0, before.1, after.0, after.1, ind,
        if ok { "PASS" } else { "FAIL" }
    ));
}

fn hide_checked(app: &AppHandle, tag: &str) {
    let w = app.get_webview_window("indicator").unwrap();
    let before = foreground();
    let _ = w.hide();
    thread::sleep(Duration::from_millis(120));
    let after = foreground();
    log(format!(
        "{tag} HIDE fg_before={:#x} fg_after={:#x} -> {}",
        before.0, after.0,
        if before.0 == after.0 { "PASS" } else { "FAIL" }
    ));
}

fn main() {
    *LOG.lock().unwrap() = OpenOptions::new()
        .create(true)
        .append(true)
        .open("tauri-verify.log")
        .ok();
    let args: Vec<String> = std::env::args().collect();
    let cycles: Option<u32> = args
        .iter()
        .position(|a| a == "--cycle")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok());
    log(format!("start pid={} args={:?}", std::process::id(), &args[1..]));

    let ptt = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::F9);
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, ev| {
                    if sc == &ptt {
                        match ev.state() {
                            ShortcutState::Pressed => show_checked(app, "hotkey"),
                            ShortcutState::Released => hide_checked(app, "hotkey"),
                        }
                    }
                })
                .build(),
        )
        .setup(move |app| {
            // PARSEL_NO_INDICATOR=1: tray + hotkey only, no webview at all (idle baseline).
            if std::env::var("PARSEL_NO_INDICATOR").is_ok() {
                log("no indicator (baseline)");
                let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&quit])?;
                TrayIconBuilder::new()
                    .icon(app.default_window_icon().unwrap().clone())
                    .menu(&menu)
                    .on_menu_event(|app, e| if e.id() == "quit" { app.exit(0) })
                    .build(app)?;
                return Ok(());
            }
            // PARSEL_PAGE=static.html loads the Indicatore without the CSS animation (idle-CPU A/B).
            let page = std::env::var("PARSEL_PAGE").unwrap_or_else(|_| "index.html".into());
            log(format!("indicator page {page}"));
            let w = WebviewWindowBuilder::new(app, "indicator", WebviewUrl::App(page.into()))
                .title("Parsel indicator")
                .inner_size(220.0, 56.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible_on_all_workspaces(true)
                .focused(false)
                .focusable(false)
                .visible(false)
                .build()?;
            place(&w);
            let _ = w.set_ignore_cursor_events(true);
            log(format!("indicator built hwnd={:#x}", indicator_hwnd(&w)));

            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("tauri-verify")
                .menu(&menu)
                .on_menu_event(|app, e| {
                    if e.id() == "quit" {
                        app.exit(0)
                    }
                })
                .build(app)?;

            // Non-fatal: another app may own the combo (Ctrl+Alt+Space was taken on the test machine).
            match app.global_shortcut().register(ptt) {
                Ok(()) => log("hotkey Ctrl+Alt+F9 registered"),
                Err(e) => log(format!("hotkey registration failed: {e}")),
            }

            if let Some(n) = cycles {
                let h = app.handle().clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(3));
                    for i in 1..=n {
                        show_checked(&h, &format!("cycle {i}/{n}"));
                        thread::sleep(Duration::from_millis(400));
                        hide_checked(&h, &format!("cycle {i}/{n}"));
                        thread::sleep(Duration::from_millis(400));
                    }
                    log("cycle done");
                    h.exit(0);
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
