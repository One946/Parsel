# Research: desktop framework for tray, Indicatore and settings

Ticket: [#4](https://github.com/One946/Parsel/issues/4) (parent map [#1](https://github.com/One946/Parsel/issues/1)).
Researched 2026-11-28 against official docs, docs.rs API references and the frameworks' own issue trackers.

## Question

Which desktop framework gives, on Windows, macOS and Linux X11:

1. a **tray icon**,
2. an always-on-top **Indicatore** that does **not steal focus** from the window that will receive the Inserimento,
3. a **settings window**,

while staying light at idle (Parsel always runs in the background) and making it easy to call a native Motore (whisper.cpp family), global hotkey / text injection libraries and microphone capture?

## Answer

**Recommended: Tauri v2, with all native work in the Rust core** (audio via `cpal`, Motore via `whisper-rs`, hotkeys via the global-shortcut plugin, Inserimento via a Rust crate decided in its own ticket). The web frontend is only used for the Indicatore and settings windows.

**Runner-up: Qt 6** (PySide6 or C++). It has the most mature, documented window flags for a non-activating overlay and the best Linux tray coverage, but Python packaging is heavier, and the native integration would be Python bindings or C++.

The non-focus-stealing Indicatore is the riskiest requirement for every candidate. It must be checked in a prototype on all three OSes before the stack is locked (see "Risks" below).

## Comparison

| | Tauri v2 | Electron | Qt 6 / PySide6 | Wails | egui/eframe + tray-icon |
|---|---|---|---|---|---|
| Tray | Built in (`tray-icon` feature); Linux limits on events/left-click | Built in; Linux via StatusNotifierItem, falls back to GtkStatusIcon | `QSystemTrayIcon`; Linux via SNI **or** XEmbed | v3 only (v2 has none documented) | `tray-icon` crate (same as Tauri) |
| Non-focus overlay | `focusable(false)` + `always_on_top` + `skip_taskbar`; macOS: NSPanel plugin | `focusable:false`, `showInactive()`, `type:'panel'` (macOS), `type:'toolbar'/'notification'` | `WindowDoesNotAcceptFocus`, `Tool` (=NSPanel on macOS), `WA_ShowWithoutActivating`, `WindowTransparentForInput` | Not researched in depth | `with_active(false)` **unsupported on X11** |
| Idle footprint / size | Small binary (no bundled engine), uses OS webview | Bundles Chromium + Node; largest | Qt libs + (PySide) Python runtime | Small, OS webview (like Tauri) | Smallest; no webview |
| Native code | Rust native; C/C++ via Rust FFI | Node native addons (N-API) | C++ native; Python via bindings | Go via cgo | Rust native |
| Audio | `cpal` in Rust | `getUserMedia` in renderer or native addon | Qt Multimedia or Python libs | Go libs or cgo | `cpal` |
| Push-to-talk hotkey | Plugin reports `Pressed` **and** `Released` | `globalShortcut` press only | No global hotkey in Qt; external lib | External lib | External crate |
| Maturity | 2.13.0 (Nov 2026), active | Major every 8 weeks, 3 majors supported | Very mature | v3.1.0 stable just shipped (Nov 2026) | egui 0.37, pre-1.0 |

### Tauri v2

- **Tray**: enable the `tray-icon` feature; `TrayIconBuilder` in Rust or `TrayIcon.new` in JS. Tray click events on Linux: "Unsupported. The event is not emitted even though the icon is shown and will still show a context menu on right click." ([Tauri system tray guide](https://v2.tauri.app/learn/system-tray/)). On Linux, `show_menu_on_left_click` is unsupported, tooltip is unsupported unless the `linux-ksni` feature is on, and "Sometimes the icon won't be visible unless a menu is set" ([TrayIconBuilder docs](https://docs.rs/tauri/latest/tauri/tray/struct.TrayIconBuilder.html)). The underlying `tray-icon` crate (tauri-apps org, 0.27.0) uses GTK plus `libappindicator`/`libayatana-appindicator` on Linux by default, or an optional KSNI backend ([tray-icon docs](https://docs.rs/tray-icon/latest/tray_icon/)). For Parsel this is fine: the tray only needs a menu (settings, quit), and the Indicatore shows the state.
- **Overlay**: `WebviewWindowBuilder` has `focused`, `focusable`, `always_on_top`, `skip_taskbar` ("macOS: Unsupported"), `transparent`, `decorations`, `visible_on_all_workspaces`, `shadow` ([WebviewWindowBuilder, tauri 2.13.0](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindowBuilder.html)). `with_focusable` was added in tao 0.34.1 ([tao release notes](https://v2.tauri.app/release/tao/v0.34.1/)). Known caveats:
  - macOS: "If the window is already focused, it is not possible to unfocus it after calling `set_focusable(false)`" ([WebviewWindow docs](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindow.html)). So the Indicatore must be created non-focusable, not switched later.
  - tao 0.37.1 changed behaviour: a window built `with_focused(false)` no longer gets focus on later `set_visible(true)`; focus only comes from `set_focus()` ([tao 0.37.1 notes](https://v2.tauri.app/release/tao/v0.37.1/)). That is the behaviour Parsel needs, from 0.37.1 on.
  - Tauri has no built-in macOS NSPanel (non-activating panel); the open request is [tao#414](https://github.com/tauri-apps/tao/issues/414). The community plugin [tauri-nspanel](https://github.com/ahkohd/tauri-nspanel) (v2.1 branch, Tauri v2) turns a window into an NSPanel. An always-on-top, all-workspaces window can draw over fullscreen apps on other spaces on macOS ([tauri#9557](https://github.com/tauri-apps/tauri/issues/9557)).
- **Webview per OS**: WebView2 (Chromium) on Windows, WKWebView on macOS, webkit2gtk on Linux ([webview versions](https://v2.tauri.app/reference/webview-versions/)).
- **Size**: "a minimal Tauri app can be less than 600KB in size", because it does not bundle a browser engine ([Tauri intro](https://v2.tauri.app/start/)). Idle RAM is not documented first-party. On Windows the WebView2 runtime still runs its own Chromium processes, so the real idle RAM must be measured in the prototype. One mitigation: close the settings window instead of hiding it, and keep only the small Indicatore webview.
- **Native code**: the Rust core links directly to `whisper-rs` (whisper.cpp bindings, features `cuda`, `vulkan`, `metal`, `hipblas` Linux-only). The GitHub repo was archived on 2025-07-30 and moved to [Codeberg](https://codeberg.org/tazz4843/whisper-rs), where it is still maintained ([whisper-rs README](https://github.com/tazz4843/whisper-rs)).
- **Hotkeys**: the global-shortcut plugin gives Rust handlers `ShortcutState::Pressed` and `ShortcutState::Released`, which push-to-talk needs ([global-shortcut plugin](https://v2.tauri.app/plugin/global-shortcut/)).
- **Audio**: `cpal` 0.18.2 (CoreAudio on macOS; ALSA by default on Linux, with optional JACK/PipeWire/PulseAudio; Windows via the `windows` crate, optional ASIO) ([cpal docs](https://docs.rs/cpal/latest/cpal/)). Capture stays in Rust, so the webview never needs microphone permission.
- **Maturity**: tauri 2.13.0 released Nov 2026 ([releases](https://github.com/tauri-apps/tauri/releases)).

### Electron

- **Tray**: on Linux it "uses StatusNotifierItem by default" and falls back to `GtkStatusIcon`. The `click` event "might not necessarily be left mouse click" because the SNI spec does not define activation. On macOS, `click` is not emitted if a context menu is set ([Tray API](https://www.electronjs.org/docs/latest/api/tray)).
- **Overlay**: the most complete overlay API ([BaseWindow options](https://www.electronjs.org/docs/latest/api/structures/base-window-options), [BrowserWindow](https://www.electronjs.org/docs/latest/api/browser-window)):
  - `focusable: false`. On Windows it "also implies setting `skipTaskbar: true`". On Linux it "makes the window stop interacting with wm, so the window will always stay on top in all workspaces."
  - `type: 'panel'` on macOS adds `NSWindowStyleMaskNonactivatingPanel`, which is exactly a non-activating floating panel. `toolbar` on Windows; `toolbar`/`notification` etc. on Linux.
  - `showInactive()` "Shows the window but doesn't focus on it"; `setAlwaysOnTop(flag, level)` with levels up to `screen-saver`; `setIgnoreMouseEvents` for click-through.
  - `setFocusable()`: "On macOS it does not remove the focus from the window."
- **Hotkeys**: `globalShortcut` callbacks fire only "when the registered shortcut is pressed". No key-up, so push-to-talk would need a native hook anyway ([globalShortcut](https://www.electronjs.org/docs/latest/api/global-shortcut)).
- **Footprint**: ships Chromium + Node.js in every app. It has the largest bundle and the highest idle RAM of the candidates. That is a poor fit for an app that runs all the time.
- **Native code**: whisper.cpp through a Node native addon. That means building C++ against Electron's ABI on three OSes.
- **Maturity**: a new major every 8 weeks; only the latest 3 majors are supported ([timelines](https://www.electronjs.org/docs/latest/tutorial/electron-timelines)). That forces frequent upgrades on a personal tool.

### Qt 6 / PySide6

- **Tray**: `QSystemTrayIcon` supports Linux DEs that implement D-Bus StatusNotifierItem (KDE, GNOME, Xfce, LXQt, DDE) **and** X11 trays that implement the XEmbed spec. On GNOME Shell 3.26+, not all activation reasons work without extensions ([QSystemTrayIcon](https://doc.qt.io/qt-6/qsystemtrayicon.html)). This is the widest Linux coverage of the candidates.
- **Overlay**: these are documented window flags ([Qt namespace](https://doc.qt.io/qt-6/qt.html)):
  - `Qt::WindowDoesNotAcceptFocus`: "should not receive the input focus" (on Windows it also hides it from the taskbar).
  - `Qt::Tool`: "On macOS, tool windows correspond to the NSPanel class". They hide when the app is inactive unless `WA_MacAlwaysShowToolWindow` is set.
  - `Qt::WindowStaysOnTopHint`: "on some window managers on X11 you also have to pass Qt::X11BypassWindowManagerHint".
  - `Qt::WA_ShowWithoutActivating`, `Qt::WindowTransparentForInput` (click-through).
- **Packaging**: `pyside6-deploy` is "a wrapper around Nuitka"; standalone is the default since 6.12 ([pyside6-deploy](https://doc.qt.io/qtforpython-6/deployment/deployment-pyside6-deploy.html)). The bundle carries Qt libraries plus the Python runtime, so it is much larger than Tauri but smaller than Electron. Idle RAM is moderate (no browser engine).
- **Native code**: whisper.cpp from Python via bindings (e.g. pywhispercpp) or ctranslate2/faster-whisper. With Qt C++ it links directly, but C++ costs more development effort for a personal tool. Qt has no global hotkey API, so a third-party library is needed.
- **Maturity**: very mature, long-lived and stable.

### Wails

- v3.1.0 is the first stable v3 (Nov 2026); system tray is listed as a v3 feature. v2 (2.17.1) does not document a tray ([Wails releases](https://github.com/wailsapp/wails/releases)). Like Tauri, it uses the OS webview, so it is small. Native integration is Go + cgo for whisper.cpp, and Go audio and hotkey libraries are less mature than the Rust ones. v3 has only just gone stable and has fewer overlay knobs documented than Tauri or Electron. It is not recommended now.

### Native/immediate-mode: egui/eframe (+ `tray-icon`)

- Smallest footprint and pure Rust, but:
  - `ViewportBuilder::with_active` (start unfocused) is "**Unsupported**" on X11/Wayland ([egui ViewportBuilder 0.37.0](https://docs.rs/egui/latest/egui/viewport/struct.ViewportBuilder.html)). That directly hits the Indicatore requirement on Linux X11.
  - No built-in tray (needs `tray-icon` plus event-loop integration). A settings UI built in immediate mode works, but looks less native.
  - egui is pre-1.0 and breaks its API often.
- It is a viable fallback if the webview footprint of Tauri turns out to be too high, and it shares the same Rust core.

## Why Tauri over the runner-up

1. **One native language for everything that matters**: Motore (`whisper-rs`, CUDA for the reference GTX 1080), audio (`cpal`), hotkeys with press/release, Inserimento crates. No FFI boundary to Python or Node.
2. **Push-to-talk is first-party**: the global-shortcut plugin reports `Released`. Electron does not.
3. **Footprint**: no bundled engine. Settings can be destroyed when closed, so idle is the Rust core plus one tiny Indicatore webview.
4. **Overlay is achievable** with `focusable(false)` + `always_on_top` + `skip_taskbar` (Win/Linux) and `tauri-nspanel` on macOS. This is less turnkey than Electron's `type:'panel'` or Qt's flags, which is why Qt is the runner-up.

## Risks and what later tickets depend on

- **Prototype gate**: before the stack is locked, build a throwaway Tauri app with tray + Indicatore. On Windows, macOS and X11 (at least one WM, e.g. GNOME/Mutter), check that showing and hiding the Indicatore while typing in a terminal does not move focus. Also measure idle RAM/CPU on Windows (WebView2). If either fails, fall back to Qt (or to egui on the same Rust core, except for the X11 caveat).
- macOS: the Indicatore must be **created** non-focusable (or as an NSPanel); `set_focusable(false)` later does not unfocus. macOS has no `skip_taskbar`; use an Accessory activation policy (no Dock icon) for a tray-only app.
- Linux tray: no click events and no left-click menu. Design the tray as a menu only. Needs `libayatana-appindicator` at runtime (packaging ticket).
- Use tauri >= 2.x with tao >= 0.37.1 for the "no focus on show" behaviour.
- `whisper-rs` now lives on Codeberg, not GitHub (engine ticket).
- Audio capture belongs in Rust (`cpal`), not in the webview.
