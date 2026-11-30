# Parsel

A system-wide, hotkey-driven **speech-to-text** desktop app.

Press a hotkey, speak, and the transcribed text is typed into whatever window has focus: a terminal running an AI coding assistant, a browser, an editor. The primary use case is dictating prompts to AI agents from the terminal, but it works anywhere you can type.

> **Status: planning.** No code yet. The design is being worked out as a set of decision tickets in this repo's GitHub Issues (look for the `wayfinder:map` issue).

## Goals

- **Works everywhere**: transcribed text is typed into the focused window, with the clipboard as a fallback.
- **Hotkey activation**: a single key (`Pause` on Windows/Linux, `Ctrl+Shift+Space` on macOS by default). Tap to start and tap again to stop, or hold to speak and release to transcribe. Pure push-to-talk and toggle modes are available as options.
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

## License

TBD.
