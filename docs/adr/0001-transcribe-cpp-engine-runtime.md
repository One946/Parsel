# 0001 - transcribe-cpp as the Engine runtime, with dynamic GPU backends

- Status: accepted
- Date: 2026-11-30
- Issue: [#5 Scelta dello stack](https://github.com/One946/Parsel/issues/5)

## Context

The transcription-engine research ([#2](https://github.com/One946/Parsel/issues/2)) recommended whisper.cpp with Whisper large-v3-turbo q8_0, using Vulkan on Windows/Linux and Metal on macOS. The Tauri verification ([#7](https://github.com/One946/Parsel/issues/7)) measured that model on the reference machine (GTX 1080, Pascal), for 14.9 s of audio:

- **Vulkan: 1853 ms.** That leaves only ~150 ms of the 2 s budget for everything else.
- **CUDA 12.6: 776 ms.** CUDA 13 no longer supports Pascal.

We want CUDA when an NVIDIA GPU and the CUDA 12 runtime are present, and Vulkan or Metal otherwise, from a single build per OS.

`whisper-rs` and `transcribe-rs` fix the ggml backends at compile time (they link the backends statically), and `whisper-rs` has had no commits since March 2026. `transcribe-cpp` (MIT, by the authors of Handy, very active) has a `dynamic-backends` feature. It builds each backend (CPU variants, Vulkan, CUDA) as a module that is loaded at runtime, and `Backend::Auto` picks the device. Handy itself moved to it.

## Decision

Use **`transcribe-cpp`** as the Engine runtime:

- **Windows/Linux:** features `dynamic-backends` + `vulkan` + `cuda`, preferring CUDA when it loads.
- **macOS:** feature `metal`.

The model stays Whisper large-v3-turbo, in GGUF format. Parakeet, which `transcribe-cpp` also supports, is deferred until after v1.

## Consequences

- This is not whisper.cpp. It is a separate C++ library on a patched ggml. We depend on a younger project maintained by a small team.
- The backend modules (and the CUDA 12 runtime DLLs, if we ship them) must be bundled next to the executable. That belongs to the packaging ticket.
- To verify in the first implementation ticket:
  - latency on the GTX 1080 is under 2 s with CUDA and with Vulkan;
  - a CUDA module with no CUDA runtime installed falls back to Vulkan cleanly.

  If either fails, we fall back to Vulkan-only and revisit this ADR.
- Alternatives rejected:
  - `whisper-rs`: it would need two builds per OS and is stale.
  - Our own FFI over whisper.cpp built as shared libraries with `GGML_BACKEND_DL`: more code for us to own.
