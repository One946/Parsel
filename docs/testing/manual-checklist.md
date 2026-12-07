# Manual checklist

What CI cannot test: the OS's own input, clipboard and window behavior, and the installer (#18). Run it on each OS **before every release**, on the installed build (not `tauri dev`), and record the result under [Results](#results) with the date and version.

If the hardware for an OS is missing, the release still ships, with the note "<OS>: checklist not run" in the release notes.

Before starting: a speech model is downloaded and active, and the settings are at their defaults (Settings → General → Reset settings).

## Windows

### Installer

| ID | Check | Expected |
|---|---|---|
| W-I1 | Run `Parsel_<version>_x64-setup.exe` from a standard (non-admin) account. | No UAC prompt. Parsel installs into `%LOCALAPPDATA%\Parsel` and starts. |
| W-I2 | Check the install folder. | `parsel.exe` sits next to `transcribe.dll`, the `ggml-*.dll` modules, `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`. |
| W-I3 | On a machine **without** CUDA installed (or with the CUDA `bin` folder removed from `PATH`), dictate a sentence. | The text is inserted, with no error dialog about missing CUDA DLLs. In the log (`%LOCALAPPDATA%\dev.parsel.app\logs`), the line `Motore backends registered` says `backend=vulkan`. |
| W-I4 | With CUDA 12.x installed, dictate a sentence. | The line `Motore backends registered` says `backend=cuda`. |
| W-I5 | Uninstall from Settings → Apps. | No UAC prompt. The install folder is gone. |

### Dictation and Inserimento

| ID | Check | Expected |
|---|---|---|
| W-1 | **Accents.** In Notepad, dictate "Perché è già così, più o meno, là." Repeat with the Inserimento mode `type`. | `àèéìòù` come out right in both modes. |
| W-2 | **Paste in Claude Code.** In Windows Terminal running Claude Code, dictate three or four sentences, with automatic Enter off. Then turn automatic Enter on and dictate again. | The whole text lands in the prompt as one paste and is not submitted. With automatic Enter on, it is submitted once, after the whole text. |
| W-3 | **Elevated window.** Open a terminal as administrator and focus it. Press the hotkey. | The Dictation does not start (Windows does not deliver the key to a non-elevated app). Back on a normal window, the hotkey works again. If the focus moves to the elevated window *during* a Dictation, the text goes to the clipboard (Fallback appunti). |
| W-4 | **Clipboard restore.** Copy a word, dictate into Notepad, then paste with `Ctrl+V`. Open `Win+V`. | The transcript is inserted, the next `Ctrl+V` pastes the copied word, and the transcript is not in the clipboard history. |
| W-5 | **Hotkey in use.** While another app holds a combination as its global shortcut, try to set it as the hotkey in the settings. Then quit Parsel, put that combination in `settings.toml` as `hotkey` and start Parsel. | In the settings, the combination does not register (Windows delivers it to the other app only) and the previous hotkey keeps working. From `settings.toml`, the settings show an error. |
| W-6 | **Indicatore without stealing focus.** In Notepad, with the cursor blinking, start and stop a Dictation. | The Indicatore appears and disappears; the caret keeps blinking in Notepad and the text is inserted there. |

## macOS

Preview build (#30 is not done): the hotkey is `⌃⇧Space`, the Indicatore is opaque and the clipboard is restored after a timeout. The checks below cover what the preview ships; the Caps Lock → F13 hotkey and the Indicatore with `tauri-nspanel` join them with #30. On a Mac with Apple Silicon.

### Installer

| ID | Check | Expected |
|---|---|---|
| M-I1 | Open `Parsel_<version>_aarch64.dmg`, drag Parsel into Applications and open it. Get past Gatekeeper as the README says. | Parsel starts: its icon is in the menu bar and the welcome screen opens. |
| M-I2 | In Terminal: `codesign -dv --entitlements - /Applications/Parsel.app`. | `Signature=adhoc`, `flags=0x10002(adhoc,runtime)` and the entitlement `com.apple.security.device.audio-input`. |
| M-I3 | Dictate for the first time. | macOS asks for the microphone, with the text from `Info.plist`. After allowing it, the Dictation records. In the log (`~/Library/Logs/dev.parsel.app`), the line `Motore backends registered` says `metal`. |
| M-I4 | Grant Accessibility (System Settings → Privacy & Security → Accessibility), quit Parsel from the menu bar and open it again. | Parsel starts again, with no new prompt for the microphone. |
| M-I5 | Quit Parsel and move it to the Trash. | No Parsel process is left (Activity Monitor). |

### Dictation and Inserimento

| ID | Check | Expected |
|---|---|---|
| M-1 | **Accents.** In TextEdit, dictate "Perché è già così, più o meno, là." Repeat with the Inserimento mode `type`. | `àèéìòù` come out right in both modes. |
| M-2 | **Paste in Claude Code.** In Terminal.app running Claude Code, dictate three or four sentences, with automatic Enter off. Then turn automatic Enter on and dictate again. Repeat in iTerm2. | The whole text lands in the prompt as one paste and is not submitted. With automatic Enter on, it is submitted once, after the whole text. |
| M-3 | **Without Accessibility.** Turn Accessibility off for Parsel, quit it, open it again and dictate in TextEdit. | The Indicatore shows an error and the log says `keyboard simulation unavailable`. Turning Accessibility back on and restarting Parsel makes the paste work again. |
| M-4 | **Clipboard restore.** Copy a word, dictate into TextEdit, wait two seconds, then paste with `⌘V`. | The transcript is inserted and the next `⌘V` pastes the copied word. |
| M-5 | **Hotkey.** In TextEdit, tap `⌃⇧Space`, speak, tap again; then hold it, speak and release. | Both start and stop a Dictation; the space is not typed into TextEdit. |
| M-6 | **Indicatore and focus.** In TextEdit, with the cursor blinking, start and stop a Dictation. | Record what happens: whether the Indicatore appears, whether TextEdit keeps the focus (the caret keeps blinking, the text is inserted there). Not a release blocker for the preview: it feeds #11. |
| M-7 | **Idle use.** With no Dictation for 10 minutes and the model unloaded, open Activity Monitor. | Record Parsel's memory and CPU (with its `WebKit` processes), for #11. |

## Linux X11

Not supported yet (#31). To add with the port: the same checks, plus paste into Claude Code on GNOME Terminal.

## Results

One entry per release and OS: the version, the date, the machine, and each ID with ✅, ❌ (with a note) or "not run".

<!-- Example:
### v0.1.0, Windows 11 24H2, 2026-12-05, reference machine (GTX 1080)

W-I1 ✅ · W-I2 ✅ · W-I3 ✅ · W-I4 ✅ · W-I5 ✅ · W-1 ✅ · W-2 ✅ · W-3 ✅ · W-4 ✅ · W-5 ✅ · W-6 ✅
-->

### v0.1.0, Windows 11 26H2 (build 26300), 2026-12-04, reference machine (GTX 1080, Ryzen 7 5800X)

W-I1 ✅ · W-I2 ✅ · W-I3 ✅ · W-I4 ✅ · W-I5 ✅ · W-1 ✅ · W-2 ✅ · W-3 ✅ · W-4 ✅ · W-5 ✅ · W-6 ✅

- W-5: only the settings half (the combination held by another app never reaches Parsel, the previous hotkey kept working); the check was rewritten after this run, the `settings.toml` half is not run.
- W-I5: the app files are gone; the install folder survived only because it held an empty folder not created by the installer. The app data (`dev.parsel.app`, models included) was removed too.
- parsel-bench: [`2026-12-04-desktop-evj96va.md`](../../bench/results/2026-12-04-desktop-evj96va.md), the baseline. Criterion PASS (p95 445 ms). Automatica turned an English clip into Italian with turbo (en-06) and into garbage with base (en-10): #43.
