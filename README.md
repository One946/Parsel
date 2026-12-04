# Parsel

A system-wide, hotkey-driven **speech-to-text** desktop app.

Press a hotkey, speak, and the transcribed text is typed into whatever window has focus: a terminal running an AI coding assistant, a browser, an editor. The primary use case is dictating prompts to AI agents from the terminal, but it works anywhere you can type.

> **Status: early development.** The design is settled (see the `wayfinder:map` issue in GitHub Issues); implementation is underway, Windows first.

## Goals

- **Works everywhere**: transcribed text is typed into the focused window, with the clipboard as a fallback.
- **Hotkey activation**: a single key (`Pause` on Windows/Linux, Caps Lock on macOS by default). Tap to start and tap again to stop, or hold to speak and release to transcribe. Pure push-to-talk and toggle modes are available as options.
- **Multilingual**: automatic language detection across major languages, with an optional default language. Mixed speech (e.g. Italian with English technical terms) is a first-class case.
- **Local and free**: transcription runs on your machine by default. No paid services, no usage costs.
- **Fast**: under ~2 seconds from releasing the key to text appearing, for a ~15-second utterance on mid-range hardware.
- **Unobtrusive UI**: a system tray icon, a small on-screen indicator while listening/transcribing, and a settings window.
- **Cross-platform**: Windows, macOS, and Linux (X11).

## Non-goals (for now)

- Linux Wayland support
- Real-time streaming transcription / long-form dictation
- LLM-based rewriting or cleanup of the transcript
- Paid cloud transcription APIs
- Signed installers, notarization, app-store distribution, auto-updates

## Installation

### Windows

Requires Windows 10 or 11, x64. Download `Parsel_<version>_x64-setup.exe` from the [Releases](https://github.com/One946/Parsel/releases) page and check it against `SHA256SUMS-Windows.txt`:

```powershell
Get-FileHash .\Parsel_0.1.0_x64-setup.exe -Algorithm SHA256
```

The installer is per-user: it installs into `%LOCALAPPDATA%\Parsel` and needs no administrator rights. Uninstall it from Settings → Apps. The speech model is not in the installer: Parsel downloads it on first run.

**SmartScreen.** The installer is not signed, so the first time Windows shows "Windows protected your PC" ("Windows ha protetto il PC"). Click **More info → Run anyway** ("Ulteriori informazioni → Esegui comunque").

**Smart App Control.** If Smart App Control is in enforcement mode (Windows Security → App & browser control), Windows blocks unsigned apps such as Parsel, and there is no per-app exception. The only way to run Parsel is to turn Smart App Control off, and depending on the Windows version it may not be possible to turn it back on without resetting Windows.

**GPU.** Parsel picks the fastest backend it finds:

- **CUDA** on NVIDIA GPUs, when the [CUDA 12.x toolkit](https://developer.nvidia.com/cuda-12-6-3-download-archive) is installed (not 13, which dropped older GPUs). It is optional and makes transcription about 2× faster than Vulkan.
- **Vulkan** on any recent GPU, through its normal driver. Nothing to install.
- **CPU** otherwise.

### macOS and Linux

Not supported yet.

## Development

Requirements: Rust (stable), Node.js 26 and pnpm, plus the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. The Motore ([`transcribe-cpp`](https://github.com/handy-computer/transcribe.cpp), see `docs/adr/0001`) is compiled from source, so you also need CMake and, per OS:

- **Windows:** the [Vulkan SDK](https://vulkan.lunarg.com/) and the CUDA 12.x toolkit (not 13: it dropped Pascal). Build from the MSVC environment with Ninja, through `scripts\msvc.cmd`. The first build compiles `ggml-cuda` and takes about 10 minutes.
- **Linux:** `glslc` and `libvulkan-dev`.
- **macOS:** nothing more (Metal).

```sh
pnpm install
pnpm tauri dev                     # run the app (tray icon only, for now)
scripts\msvc.cmd pnpm tauri dev    # the same, on Windows
```

Layout:

- `crates/parsel-core/`: platform-independent core; must not depend on Tauri.
- `src-tauri/`: the Tauri app (tray, windows, OS integration).
- `ui/`: Svelte + TypeScript frontend. `ui/src/lib/bindings.ts` is generated from the Rust commands by `cargo test`; commit it.

Checks (the same ones CI runs on Windows, macOS and Ubuntu):

```sh
pnpm build:ui && pnpm check && pnpm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The Motore smoke test runs only when `PARSEL_SMOKE_MODEL` (a Whisper GGUF, e.g. base Q5_K_M) and `PARSEL_SMOKE_AUDIO` (whisper.cpp's `samples/jfk.wav`) are set. Quality and latency are measured on the reference audio set with `cargo run --release -p parsel-bench`: see [`bench/README.md`](bench/README.md).

To build the Windows installer locally: `scripts\msvc.cmd pnpm tauri build` (in `target\release\bundle\nsis\`).

Releasing:

1. Set the version in `src-tauri/tauri.conf.json`, `Cargo.toml` and `package.json`.
2. Push a tag `v<version>`. The `Release` workflow builds the installer and attaches it, with its SHA-256 checksums, to a **draft** release.
3. Install the draft's installer and run the [manual checklist](docs/testing/manual-checklist.md); run `parsel-bench` on the reference machine and compare with the baseline ([`bench/README.md`](bench/README.md)).
4. Publish the draft.

Logs are written to the OS log directory for `dev.parsel.app` (on Windows, `%LOCALAPPDATA%\dev.parsel.app\logs`). `RUST_LOG` overrides the level.

## License

TBD.
