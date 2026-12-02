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

## Development

Requirements: Rust (stable), Node.js 26 and pnpm, plus the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev      # run the app (tray icon only, for now)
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

Logs are written to the OS log directory for `dev.parsel.app` (on Windows, `%LOCALAPPDATA%\dev.parsel.app\logs`). `RUST_LOG` overrides the level.

## License

TBD.
