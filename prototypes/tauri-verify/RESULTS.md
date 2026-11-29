# Verifica Tauri: results (Windows)

Ticket: [Verifica Tauri: indicatore senza focus e consumo a riposo](https://github.com/One946/Parsel/issues/7), map [Parsel: speech-to-text con hotkey](https://github.com/One946/Parsel/issues/1).
Measured 2026-11-29 on the reference machine: Windows 11 Pro 10.0.26300, Ryzen 7 5800X (16 logical cores), 16 GB RAM, GTX 1080 8 GB (driver 560.94), WebView2 runtime 158.0.4370.45.
Prototype: tauri 2.13.0, tao 0.38.0, wry 0.58.2, tauri-plugin-global-shortcut 2.4.1, Rust 1.100.1. whisper.cpp commit `79b1191` (2026-11-26).

**macOS and X11 were not tested**: no machine available. Points 1–2 there and point 4 (X11 auto-repeat) remain open.

## 1. Indicatore without stealing focus: PASS (Windows)

Window: `decorations(false)`, `transparent(true)`, `always_on_top(true)`, `skip_taskbar(true)`, `focused(false)`, `focusable(false)`, `visible(false)`, `set_ignore_cursor_events(true)`; shown/hidden with `show()`/`hide()`.

`tauri-verify.exe --cycle 20` shows and hides it 20 times and logs `GetForegroundWindow()` 120 ms before and after each call (`src-tauri/src/main.rs`). Foreground was a real app the user was working in (a Chrome window).

- 40/40 checks PASS: the foreground window never changed, and was never the Indicatore.
- Cycles 7–9 had stalls up to 18 s (machine busy with a CUDA install at the time). Focus still unchanged.

Not done: the "typed characters all land in the target" variant (`bench/focus-test.ps1`). Its first run sent 6 keystrokes to an unrelated window when the prototype crashed (see "Incidents"); the script now refuses to type unless its own scratch window is foreground, but it was not re-run. The real hotkey path (press/release) uses the same `show_checked`/`hide_checked` code and was not exercised by hand.

## 2. Idle RAM/CPU: PASS on CPU with a rule; RAM is the WebView2 cost

`bench/measure-idle.ps1`: 30 s warm-up, then 180 s sampling every 10 s, over the whole process tree (the exe + every `msedgewebview2.exe` child). CPU is summed per PID (WebView2 can replace children mid-run).

| Variant | Processes | Private MB (avg) | Working set sum MB | CPU over 180 s |
|---|---|---|---|---|
| Tray only, no webview (`PARSEL_NO_INDICATOR=1`) | 1 | **2.3** | 12.9 | 0.000 s (0 %) |
| Tray + hidden Indicatore, **static** page | 7 | **~140–146** | ~330 | 0.16 s (**0.09 % of one core**) |
| Tray + hidden Indicatore, **CSS animation** | 7 | ~139–143 | ~330 | 21.5 s (**11.8 % of one core**) |

- The working-set sum double-counts shared pages; private bytes is the honest figure. ~140 MB comes almost entirely from WebView2 (6 processes); the Rust core with tray and hotkey is ~2 MB.
- A CSS animation keeps WebView2's GPU process rendering **while the window is hidden**. Rule: pause or remove animations when the Indicatore is hidden (or destroy the webview).
- Webview creation time in-process: 287 ms on a warm start, 5.3 s on the very first (cold) start after the build. Relevant if the Indicatore is created lazily on hotkey press to avoid the ~140 MB; not measured from a hotkey.

## 3. Engine latency, whisper.cpp + large-v3-turbo q8_0 on GTX 1080

`bench/bench-latency.ps1`: `whisper-server` with the model loaded once (as the app would keep it), `-l auto -t 8`, then 1 warm-up + 6 timed HTTP requests of `bench/clip-it-en-15s.wav` (14.9 s, 16 kHz mono, Windows SAPI Italian voice, IT text with EN technical terms; script `bench/make-clip.ps1`). Times are end to end per request.

| Build | Median | Min–max | Warm-up |
|---|---|---|---|
| Vulkan (Vulkan SDK 1.4.363.0) | **1853 ms** | 1851–1861 | 5057 ms |
| CUDA 12.6, `CMAKE_CUDA_ARCHITECTURES=61` | **776 ms** | 772–787 | 1041 ms |

- Both under the 2 s target, but Vulkan leaves ~150 ms for everything else (audio stop, Inserimento). CUDA is 2.4× faster.
- The Vulkan log reports `fp16: 0` for the GTX 1080 (Pascal), the likely reason for the gap.
- Same text from both: "…quando la request torna con status 401, faccio il retry… aggiornare il readme e di aprire una pull request su GitaBentrodomani." The only error is "GitHub entro domani" → "GitaBentrodomani" (synthetic voice; not a real accuracy test).
- Build notes: the CUDA installer did not add MSBuild integration to VS Build Tools ("No CUDA toolset found"); building with `-G Ninja` from `vcvars64.bat` works. CUDA must stay 12.x for Pascal (see engine research).

## 4. X11 key release vs auto-repeat: not tested

No X11 machine.

## Other facts surfaced

- `Ctrl+Alt+Space` was already registered by another app on the test machine (`HotKey already registered`); the prototype moved to `Ctrl+Alt+F9`. A failed registration must not be fatal: the prototype originally panicked in `setup` and exited.

## Incidents

- First focus-test run: the prototype crashed on the hotkey error before cycling; Windows moved the foreground to the user's Chrome window and the harness typed 6 digits into it before stopping. The harness now never types unless its scratch target is the foreground window, and stops typing for good the first time it is not.

## Reproduce

```
cd src-tauri && cargo build --release           # needs VS Build Tools (C++), Rust; icons via bench/make-icon.ps1
target\release\tauri-verify.exe --cycle 20      # focus check, log in tauri-verify.log
powershell -File bench\measure-idle.ps1 -Exe src-tauri\target\release\tauri-verify.exe   # env PARSEL_PAGE / PARSEL_NO_INDICATOR for variants
powershell -File bench\bench-latency.ps1 -Server <whisper-server.exe> -Model <ggml-large-v3-turbo-q8_0.bin> -Clip bench\clip-it-en-15s.wav
```
