# Research: local transcription engine for Parsel

Ticket: [One946/Parsel#2](https://github.com/One946/Parsel/issues/2). Researched 2026-11-28.

Constraints (from map #1): Windows / macOS / Linux X11; local and free (cloud only if free to the
user); < 2 s latency for ~15 s of speech on the reference machine (GTX 1080 8 GB, Ryzen 7 5800X,
16 GB); short dictations transcribed on release, no streaming; auto language detection plus a
forceable language; mixed Italian + English technical terms is a key case; model downloaded at
first run.

## Recommendation

- **Default engine: whisper.cpp** (MIT), embedded as a native library.
- **Default model: Whisper `large-v3-turbo`, ggml `q8_0` (874 MB)**; `q5_0` (574 MB) as the
  "smaller download" variant of the same model.
- **GPU backend on Windows/Linux: Vulkan by default**, CUDA as an optional build. On macOS
  (Apple Silicon): Metal, optionally with the Core ML / ANE encoder.
- **CPU-only fallback:** NVIDIA **Parakeet TDT 0.6B v3** (int8, ONNX) for its 25 European
  languages (Italian included), or Whisper `small` / `base` (q5_1) when the language must be
  forced or falls outside those 25.
- **Cloud:** don't ship one by default. At most, an optional "bring your own free API key"
  backend later (e.g. Groq Whisper); see the cloud section.

Why: whisper.cpp is the only option that covers all three OSes with GPU acceleration
(CUDA/Vulkan/Metal) from a single C/C++ code base with no Python runtime. It has maintained
bindings for Rust, Node, Python, Go and others, and `large-v3-turbo` gives near-large-v3
multilingual quality at about 8x the speed of large, with automatic language detection, a
forceable language, and an `initial_prompt` to steer technical vocabulary.

## Candidates compared

| Engine / model | License | Languages | Language detect / force | Platforms & accel | Bindings |
|---|---|---|---|---|---|
| **whisper.cpp** + Whisper models | MIT (code); Whisper weights MIT | 99 | Yes / yes (`language="auto"` or code; `whisper_lang_auto_detect`) | CPU (AVX/NEON), CUDA, Vulkan, Metal, Core ML/ANE, OpenVINO, ROCm | C API; Rust (whisper-rs), JS, Go, Java, .NET, Python, Swift… |
| **faster-whisper** (CTranslate2) + Whisper models | MIT | 99 | Yes / yes (`language=`, `info.language_probability`) | CPU, CUDA 12 + cuDNN 9; ROCm wheels; Metal only experimental (`mps`) | Python only (CTranslate2 also has C++) |
| **Parakeet TDT 0.6B v3** (NVIDIA) | CC-BY-4.0 | 25 European (incl. it, en) | Yes / **not documented** | NeMo (Linux, Volta+ GPUs officially); ONNX/CPU via transcribe-rs, sherpa-onnx | Rust (transcribe-rs), Python (NeMo), C++ |
| **Voxtral Mini 3B** (Mistral) | Apache 2.0 | 8 (incl. it) | Yes / yes | vLLM / Transformers, **~9.5 GB VRAM** in bf16 | Python |

Voxtral is out: it needs ~9.5 GB of VRAM in bf16/fp16, over the GTX 1080's 8 GB, and it runs on a
Python/vLLM stack ([model card](https://huggingface.co/mistralai/Voxtral-Mini-3B-2507)).

### Whisper model sizes

From [openai/whisper](https://github.com/openai/whisper) (speed is relative to large, A100, English):

| Model | Params | VRAM (PyTorch) | Rel. speed |
|---|---|---|---|
| small | 244 M | ~2 GB | ~4x |
| medium | 769 M | ~5 GB | ~2x |
| large(-v3) | 1550 M | ~10 GB | 1x |
| **turbo (large-v3-turbo)** | 809 M | ~6 GB | ~8x |

`large-v3-turbo` is large-v3 with its decoder cut from 32 layers to 4. It is "way faster, at the
expense of a minor quality degradation". It is MIT-licensed and multilingual only, and it cannot
translate, which Parsel doesn't need
([model card](https://huggingface.co/openai/whisper-large-v3-turbo)).

ggml download sizes ([ggerganov/whisper.cpp on HF](https://huggingface.co/ggerganov/whisper.cpp/tree/main)):

| File | Size |
|---|---|
| ggml-large-v3-turbo.bin (f16) | 1.62 GB |
| **ggml-large-v3-turbo-q8_0.bin** | 874 MB |
| ggml-large-v3-turbo-q5_0.bin | 574 MB |
| ggml-large-v3.bin / -q5_0 | 3.1 GB / 1.08 GB |
| ggml-medium-q5_0.bin | 539 MB |
| ggml-small.bin / -q5_1 | 488 MB / 190 MB |
| ggml-base.bin / -q5_1 | 148 MB / 59.7 MB |

The whisper.cpp README gives runtime memory per size: small ~852 MB, medium ~2.1 GB, large
~3.9 GB (f16; quantized models use less) ([whisper.cpp](https://github.com/ggml-org/whisper.cpp)).

## Latency

### Published figures

- whisper.cpp's own bench (`scripts/bench-all-gg.txt`, figures in ms): **V100 CUDA,
  large-v3-turbo: encoder 128 ms (76 ms with flash attention)**, about 1.3–1.4 ms per decoded
  token. **M2 Ultra Metal, large-v3-turbo: encoder 222 ms (149 ms with FA)**, about 1.3–1.5 ms per
  token ([bench-all-gg.txt](https://raw.githubusercontent.com/ggml-org/whisper.cpp/master/scripts/bench-all-gg.txt)).
  Whisper always encodes a 30 s window, so encoder cost is fixed per dictation, and a 15 s
  dictation is about 40–60 decoded tokens.
- faster-whisper README (13 min of audio, RTX 3070 Ti, large-v2, beam 5): faster-whisper fp16
  1m03s and whisper.cpp 1m05s, with no real difference between the two. On CPU (i7-12700K, 8
  threads, `small`): whisper.cpp fp32 2m05s, faster-whisper int8 1m42s
  ([faster-whisper](https://github.com/SYSTRAN/faster-whisper)).
- Parakeet int8 via transcribe-rs: **about 20x real time on a Ryzen 5700X** (Zen 3, the same
  family as the reference 5800X), about 30x on an M4 Max
  ([transcribe-rs](https://github.com/cjpais/transcribe-rs)).

### Estimate for the reference machine (needs confirming by prototype)

There is no published whisper.cpp benchmark for the GTX 1080 (Pascal, sm_61). A Pascal GTX 1080
has ~9 TFLOPS FP32, about 0.6x a V100's FP32 throughput, and very slow native FP16, so expect it
to run several times slower than the V100 figures above. Even at 3–4x slower, large-v3-turbo comes
to roughly 0.4–0.6 s of encoding plus ~0.1–0.3 s of decoding for 15 s of speech, inside the 2 s
budget with margin. **This is an extrapolation and must be measured** (`whisper-bench` and a real
15 s IT/EN clip, comparing the CUDA and Vulkan builds) in the prototype/stack ticket.

- CPU-only on the 5800X: Parakeet v3 int8 at ~20x real time gives **~0.75 s for 15 s**, within
  target. Whisper `small` on CPU is borderline by extrapolation from the faster-whisper CPU table
  (~13 min in ~1m42s–2m05s, so about 2 s for 15 s, but the fixed 30 s window makes short clips
  relatively worse). `base` is comfortably fast. Turbo on CPU will likely exceed 2 s.
- Apple Silicon: turbo through Metal is fast on high-end chips (M2 Ultra encoder 0.15–0.22 s). On
  base M1/M2 chips, expect it to be several times slower. Still likely under 2 s, but not verified.

## GTX 1080 / Pascal caveat (important for packaging)

- **CUDA Toolkit 13.0 removed offline compilation and library support for Maxwell, Pascal and
  Volta.** Binaries built with CUDA 12.x keep working, and new cuBLAS/cuDNN releases will not
  support these GPUs ([CUDA 13.0 blog](https://developer.nvidia.com/blog/whats-new-and-important-in-cuda-toolkit-13-0/),
  [CUDA features archive](https://docs.nvidia.com/cuda/archive/13.4.1/cuda-features-archive/index.html)).
  PyTorch dropped pre-Turing builds as well ([PyTorch notice](https://dev-discuss.pytorch.org/t/notice-cuda-12-6-wheels-will-no-longer-be-published-from-pytorch-2-15-drops-maxwell-pascal-volta/3432)).
- So a CUDA build for the reference GPU must stay pinned to the CUDA 12.x toolchain.
  faster-whisper's current CTranslate2 needs CUDA 12 + cuDNN 9, a sizeable redistributable on top
  of the app ([faster-whisper](https://github.com/SYSTRAN/faster-whisper)).
- **Vulkan** (whisper.cpp) needs only the GPU driver, works across vendors (NVIDIA/AMD/Intel), and
  is not tied to CUDA's support window. That is why Vulkan is the recommended default GPU backend
  on Windows/Linux. Handy, an existing MIT Tauri dictation app, already ships whisper.cpp with
  Vulkan on Windows ([Handy](https://github.com/cjpais/Handy)). CUDA can remain an optional build
  if the prototype shows a meaningful gain.

## Language detection, forcing, mixed IT + EN

- whisper.cpp: `whisper_full_params.language` accepts `"auto"`/`""` for detection or an ISO code
  to force a language; there is also `detect_language` and `whisper_lang_auto_detect()`, which
  returns per-language probabilities. `initial_prompt` (plus `carry_initial_prompt`) and
  `prompt_tokens` let you bias the vocabulary
  ([whisper.h](https://github.com/ggml-org/whisper.cpp/blob/master/include/whisper.h)).
- faster-whisper: `language=` forces a language, and `info.language` /
  `info.language_probability` report detection.
- Parakeet v3: detects the language automatically, but the model card documents no way to force
  it, and it covers only 25 European languages
  ([model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3)). That is why it is only the
  CPU fallback.
- **Mixed Italian + English technical terms:** no source benchmarks code-switched IT/EN. Whisper
  detects one language per 30 s window, so a dictation is decoded as Italian with English words
  embedded. The practical levers are: (1) let the user fix the language to Italian so detection
  can't flip to English on term-heavy sentences; (2) an `initial_prompt` listing the user's
  technical vocabulary (e.g. "commit, branch, pull request, deploy, Kubernetes…"). Both are
  supported natively. This must be tested explicitly with the reference IT/EN audio set (map #1,
  testing strategy).
- Italian quality: Parakeet v3 reports Italian WER of 3.00% on FLEURS and 10.08% on MLS
  (greedy, no LM, punctuation removed). Whisper per-language WER figures are in the large-v3
  model card and the paper's appendices
  ([openai/whisper](https://github.com/openai/whisper)). Both models output punctuation and
  casing.

## Bindings (input for the stack ticket)

| Language | Option | Notes |
|---|---|---|
| **Rust** | [`whisper-rs`](https://codeberg.org/tazz4843/whisper-rs) | Unlicense. Features `cuda`, `vulkan`, `metal`, `hipblas`, `openblas`. **The GitHub repo was archived on 2025-07-30 and moved to Codeberg** ([GitHub](https://github.com/tazz4843/whisper-rs)) |
| **Rust** | [`transcribe-rs`](https://github.com/cjpais/transcribe-rs) | MIT. One API over whisper.cpp (Metal/Vulkan/CUDA) and ONNX engines (Parakeet, Canary, Moonshine, SenseVoice…; CUDA/DirectML/CoreML/ROCm). Used by Handy. Covers both the default and the Parakeet fallback |
| Node | in-repo JS binding of whisper.cpp; whisper.cpp addon | |
| Python | faster-whisper; pywhispercpp and others for whisper.cpp | faster-whisper is Python-only and needs CUDA 12/cuDNN 9 redistributables for GPU |
| C/C++ | whisper.cpp C API directly | |
| Go, Java, .NET, Swift | listed in the whisper.cpp README | |

whisper.cpp itself is active: latest release v1.9.6 on 2026-11-23. faster-whisper's latest
release is v1.2.1 (2025-10-31), per the GitHub releases API.

## Licenses

All compatible with an open source personal tool:

- whisper.cpp: MIT. Whisper code and weights (incl. turbo): MIT.
- faster-whisper and CTranslate2: MIT.
- whisper-rs: Unlicense. transcribe-rs: MIT.
- Parakeet TDT 0.6B v3: **CC-BY-4.0**, which requires attribution (credit NVIDIA in the
  About/licenses screen).
- Voxtral: Apache 2.0 (excluded for VRAM reasons, not license).

## Free cloud options

- **Groq** serves `whisper-large-v3` and `whisper-large-v3-turbo`. Its rate-limit page lists 20
  RPM, 2K requests/day, 7.2K audio-seconds/hour and 28.8K audio-seconds/day for these models, but
  labels the table as "base limits for the Developer plan". The free-plan values were not
  extractable, so free availability and limits **must be verified** before offering it
  ([Groq rate limits](https://console.groq.com/docs/rate-limits)).
- Any cloud option would need each user's own API key and account, would send audio off the
  machine, and would depend on a third party's free tier, which can change at any time. It adds
  little given that local turbo already fits the latency budget. Recommendation: **no cloud in
  v1**. If added later, make it an opt-in "OpenAI-compatible transcription endpoint + user's
  key" backend (transcribe-rs already has an OpenAI-API engine).

## Facts later tickets depend on

1. Engine = whisper.cpp, via Rust (whisper-rs or transcribe-rs). This favours a Rust/Tauri stack,
   and Python is not required.
2. Default model `ggml-large-v3-turbo-q8_0.bin` (874 MB). Offer `q5_0` (574 MB), `small-q5_1`
   (190 MB) and `base-q5_1` (60 MB) in settings, all downloaded from Hugging Face at first run.
3. GPU: Vulkan (Win/Linux) and Metal (macOS) by default. If CUDA is offered, it must be built
   with CUDA 12.x for Pascal.
4. Settings need: language (auto / fixed), optional vocabulary prompt, model choice, backend
   (auto / GPU / CPU).
5. Latency on the GTX 1080 is extrapolated, not measured. Measure it in the prototype.
6. CPU fallback with Parakeet v3 needs ONNX Runtime and CC-BY attribution, and cannot force the
   language.
