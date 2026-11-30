# Installation and packaging per OS

Research for [issue #16](https://github.com/One946/Parsel/issues/16) (parent map: #1).
Researched 2026-11-30. Scope: Windows x64, macOS (Apple Silicon first), Linux X11.

Constraints from the map and earlier decisions: no code signing, no
notarization, no store, no auto-updates (map #1). Tauri v2 + Rust. The Engine
is `transcribe-cpp` with `dynamic-backends` + `vulkan` + `cuda` on
Windows/Linux and `metal` on macOS ([ADR 0001][adr-0001], on branch
`decision/stack`). The reference GPU is a GTX 1080 (Pascal), so CUDA must stay
on the 12.x toolchain ([engine research](transcription-engine.md)). Model files
are downloaded at first run and are not part of the installer.

## TL;DR

- **Formats.** Windows: **NSIS, per-user** (Tauri's default `currentUser`
  mode, no admin, installs to `%LOCALAPPDATA%`). macOS: **.dmg holding an
  ad-hoc signed .app**, Apple Silicon only in v1. Linux: **.deb built on Ubuntu
  22.04** as the main package, plus an **AppImage** for other distros.
- **CUDA runtime: do not bundle it in v1.** cuBLAS alone is ~770 MB on
  Windows for CUDA 12.9 (`cublasLt64_12.dll` is 669 MB). NVIDIA's EULA *does*
  allow redistributing `cudart` and `cuBLAS`, so this is a size choice, not a
  license block. `transcribe-cpp` itself never ships the CUDA runtime: its
  CUDA module loads only if `cudart64_12.dll`/`cublas*64_12.dll` can be found,
  and otherwise it is skipped quietly and Vulkan takes over. Ship our own
  `ggml-cuda` module (built for `sm_61`) and rely on an installed CUDA 12
  toolkit, which the CUDA installer puts on `PATH`. An optional in-app
  download of the runtime from NVIDIA can come later.
- **Backend modules** go next to the executable on Windows and in
  `/usr/lib/<productName>/` on Linux, through Tauri `resources`, staged from
  `DEP_TRANSCRIBE_CPP_RUNTIME_DIR`/`DEP_TRANSCRIBE_CPP_MODULE_DIR` in
  `build.rs`. This is the pattern `transcribe-cpp` documents and Handy ships.
  macOS links Metal statically, so there is nothing to stage there.
- **Native deps.** WebView2 is part of Windows 10 (April 2018+) and 11. Keep
  the default `downloadBootstrapper`. On Linux, `.deb` declares
  `libwebkit2gtk-4.1-0`, `libgtk-3-0` and the appindicator library found at
  build time. The AppImage bundles WebKitGTK and the appindicator `.so`, but
  it **must not bundle `libvulkan.so`**.
- **Autostart:** never turn it on silently from the installer. Offer it as a
  first-run checkbox and as a setting.
- **Unsigned warnings.** Windows SmartScreen: "More info → Run anyway".
  **Smart App Control in enforcement mode blocks unsigned apps outright.**
  macOS 15+: there is no Control-click bypass any more. The user goes to
  System Settings → Privacy & Security → **Open Anyway** (about one hour
  window, password), or runs `xattr -dr com.apple.quarantine`. Apple Silicon
  requires at least an ad-hoc signature, so set `signingIdentity: "-"`.
- **CI.** Use `tauri-apps/tauri-action` with a matrix of `windows-latest`,
  `macos-latest` (arm64) and `ubuntu-22.04`. CUDA 12.x on the Windows runner
  comes from `Jimver/cuda-toolkit` (network install, `nvcc`+`cudart`+`cublas`
  sub-packages), as `transcribe-cpp`'s own CUDA workflow does. No standard
  runner has a GPU, so CI can only smoke-test the CPU/no-driver path.

## 1. Bundle format per OS

### Windows: NSIS vs MSI

| | NSIS (`-setup.exe`) | MSI (WiX) |
|---|---|---|
| Install scope | `installMode`: `currentUser` (**default**, no admin, `%LOCALAPPDATA%`), `perMachine` (admin) or `both` ([Tauri][tauri-win]). The template sets `RequestExecutionLevel user` for `currentUser` and `$LOCALAPPDATA\${PRODUCTNAME}` as `INSTDIR` ([installer.nsi][tauri-nsi]) | Tauri's WiX template hard-codes `InstallScope="perMachine"` under `ProgramFiles64Folder` ([main.wxs][tauri-wxs]). Admin/UAC is needed |
| Build host | Windows. Cross-compiling from Linux/macOS works "with caveats" and is "not tested as much" ([Tauri][tauri-win]) | Windows only, because WiX runs only on Windows ([Tauri][tauri-win]) |
| Updater | Supported ([updater][tauri-updater]) | Supported ([updater][tauri-updater]) |
| Windows 7 | Supported with `downloadBootstrapper` | Does not work out of the box on Windows 7 ([Tauri][tauri-win]) |

**Choice: NSIS `currentUser`.** For an unsigned personal tool, not needing
admin avoids a UAC prompt on top of the SmartScreen prompt. A per-user install
also matches autostart under `HKCU\...\Run` (section 4). Updates are out of
scope (map #1), but NSIS would not block adding them later. Note that the
Tauri updater requires its own update signature, which "cannot be disabled"
([updater][tauri-updater]). That is a minisign key, not Authenticode, so it
does not conflict with "no code signing".

Size: the installer holds the Tauri exe, the `transcribe-cpp` DLLs and the
backend modules. For scale, the upstream Windows `cpu-vulkan` native bundle
is 17 MB compressed, and its `ggml-vulkan.dll` is 43 MB uncompressed
([transcribe.cpp v0.5.2 release][tcpp-release]). The CUDA module is the large
part (section 2).

### macOS: .app inside a .dmg

- Tauri builds a `.app`, and `--bundles dmg` wraps it in a DMG, built on a
  Mac ([Tauri DMG][tauri-dmg]).
- **An ad-hoc signature is effectively mandatory.** On Apple Silicon, "the
  operating system enforces that any executable must be signed before it's
  allowed to run … a simple ad-hoc signature is sufficient". The linker signs
  ad-hoc automatically, but tools that modify a binary after linking require
  a manual `codesign` ([Apple, Big Sur universal apps notes][apple-bigsur]).
  Tauri: set `bundle.macOS.signingIdentity` to `"-"` for an ad-hoc signature.
  It "is useful on ARM (Apple Silicon) devices, where code-signing is required
  for all apps from the Internet". It "does not prevent MacOS from requiring
  users to whitelist the installation" ([Tauri macOS signing][tauri-macsign]).
  Without signing, Tauri warns that the app is reported as broken when it is
  downloaded through a browser ([same page][tauri-macsign]).
- **Hardened runtime defaults to `true`** in Tauri's config
  ([config.rs][tauri-config]). With the hardened runtime on, microphone access
  needs the `com.apple.security.device.audio-input` entitlement, a Hardened
  Runtime "Resource Access" capability ([Apple][apple-audio-ent]). Handy ships
  exactly this: `signingIdentity: "-"`, `hardenedRuntime: true` and an
  `Entitlements.plist` ([Handy tauri.conf.json][handy-conf]). Either do the
  same or set `hardenedRuntime: false`. Without that, dictation fails silently
  on macOS. *Not tested on a Mac.*
- macOS backend: the `metal` feature links statically, so there are no
  modules to ship ([transcribe-cpp README][tcpp-readme-pack]). Handy builds
  Intel Macs CPU-only, because ggml-metal's shader compile hangs on some AMD
  GPUs ([Handy Cargo.toml][handy-cargo]). For v1, Parsel should ship
  **aarch64 only** and leave Intel out or make it CPU-only.
- **TCC grants and ad-hoc signatures:** Accessibility/Microphone grants are
  tied to the code signature, so ad-hoc builds lose them on every update
  ([hotkeys research](hotkeys-and-insertion.md)). This belongs in the update
  notes and in #17.

### Linux X11: .deb vs AppImage (vs .rpm)

| | `.deb` | AppImage |
|---|---|---|
| WebKitGTK / GTK | Declared as `Depends: libwebkit2gtk-4.1-0, libgtk-3-0`. The CLI adds them ([rust.rs][tauri-cli-rs], [Tauri deb][tauri-deb]) | Bundled. The bundler runs linuxdeploy with the `gtk` plugin and copies `WebKitNetworkProcess`, `WebKitWebProcess` and the injected bundle from `webkit2gtk-4.1` ([linuxdeploy.rs][tauri-linuxdeploy]) |
| Tray library | When the `tray-icon` feature is on, adds `libayatana-appindicator3-1` **or** `libappindicator3-1`, whichever pkg-config finds on the build host. `TAURI_LINUX_AYATANA_APPINDICATOR=1` forces Ayatana ([rust.rs][tauri-cli-rs], [env vars][tauri-env]) | The same `.so` is copied into `/usr/lib/` of the AppImage ([rust.rs][tauri-cli-rs]) |
| Size | Small. Tauri's AppImage page gives 2–6 MB for a normal package | "70+ MB", more with `bundleMediaFramework` ([Tauri AppImage][tauri-appimage]) |
| glibc | Build on the oldest base you support that still has WebKitGTK 4.1 (Ubuntu 22.04 / Debian 12) ([Tauri deb][tauri-deb]) | Same advice ([Tauri AppImage][tauri-appimage]) |
| Runtime req. | apt resolves the deps | FUSE 2. Ubuntu 22.04+ needs `libfuse2` (`libfuse2t64` on 24.04), or `--appimage-extract-and-run` ([AppImage docs][appimage-fuse]) |
| Updater | Not listed ([updater][tauri-updater]) | Supported ([updater][tauri-updater]) |
| Install scope | System-wide (`sudo apt install ./x.deb`) | Per-user, nothing to install |

- **Resource location:** on Linux, Tauri resolves resources to
  `<exe>/../lib/<productName>`, i.e. `/usr/lib/<productName>/` for a deb. On
  Windows, resources always sit in the executable's folder
  ([tauri-utils platform.rs][tauri-platform]).
- **Do not bundle the Vulkan loader in the AppImage.** Khronos: bundling the
  loader is "strongly discouraged"; on Linux it "is generally provided …
  through the system package manager" ([Vulkan-Loader docs][vk-loader]). Handy
  passes `LINUXDEPLOY_EXCLUDED_LIBRARIES='libvulkan.so*;libwayland-client.so*'`
  to linuxdeploy and installs a current linuxdeploy, because Tauri's mirrored
  one predates that variable ([Handy build.yml][handy-buildyml]). The deb
  should declare `libvulkan1` in `bundle.linux.deb.depends`. *(Our
  recommendation, not verified on a clean system.)*
- Tauri also has a `linux-ksni` feature that uses the StatusNotifierItem D-Bus
  protocol instead of libappindicator ([tauri lib.rs][tauri-librs]). It is
  worth checking in #11, since it drops a native dependency.
- `.rpm` is cheap to add if someone asks (Handy ships it), but it is not
  needed for v1.

## 2. CUDA 12.x runtime and backend modules

### How transcribe-cpp loads backends

- With `dynamic-backends`, each backend (per-ISA CPU tiers, Vulkan, CUDA) is a
  loadable module. The host must call `init_backends(dir)` or
  `init_backends_default()` once, before the first model load
  ([backend.rs][tcpp-backend]).
- `init_backends_default()` scans **only the directory containing the loaded
  libtranscribe** (`GetModuleFileNameW` / `dladdr`) ([transcribe.cpp][tcpp-cpp]).
  `init_backends(dir)` scans "ONE caller-named directory … it never widens the
  search" ([transcribe.cpp][tcpp-cpp]).
- **Degradation contract:** "ggml tolerates every per-module failure (missing
  system deps -> dlopen fails -> module skipped)" ([transcribe.cpp][tcpp-cpp]).
  On Windows, ggml loads modules with `LoadLibraryW(full path)` under
  `SetErrorMode(SEM_FAILCRITICALERRORS)`, so a missing `cudart64_12.dll`
  produces no error dialog ([ggml-backend-dl.cpp][tcpp-dl]). If **zero**
  devices register, init fails loudly ([transcribe.cpp][tcpp-cpp]). The CPU
  modules guarantee that never happens in a correct package.
- **Build-time paths:** the crate forwards `DEP_TRANSCRIBE_CPP_RUNTIME_DIR`
  (the shared libs) and `DEP_TRANSCRIBE_CPP_MODULE_DIR` (the backend modules)
  to the app's `build.rs`. The README's recipe copies both into a stable
  folder (`transcribe-libs/`) referenced by `tauri.conf.json`
  `"resources": { "transcribe-libs/*": "." }`. It matches libraries **by name**
  so Linux SONAME files are kept ([transcribe-cpp README][tcpp-readme-pack]).
  `MODULE_DIR` comes from the CMake install manifest: `GGML_BACKEND_DIR`, or
  `bin/` by default ([transcribe-install.cmake][tcpp-install]).
- **Handy's working layout** ([Handy build.rs][handy-buildrs],
  [tauri.windows.conf.json][handy-winconf]):
  - Windows: `transcribe-libs` → `.`, i.e. next to `handy.exe`. DLL deps
    resolve from the exe folder. Handy also stages `msvcp140`/`vcruntime140`
    app-local, because the native code links the VC++ runtime with `/MD`.
  - Linux: deb/rpm map `transcribe-libs` to `/usr/lib/Handy`, and the AppImage
    maps it to `/usr/lib`. The binary gets the rpath
    `$ORIGIN/../lib/Handy:$ORIGIN/../lib`. Handy dedups the SONAME symlink
    chains to avoid ldconfig warnings.
  - Linux CI pre-builds the app and puts the `transcribe-cpp-sys` lib dir on
    `LD_LIBRARY_PATH`, because linuxdeploy hard-fails on an unresolved
    `libtranscribe.so` ([Handy build.yml][handy-buildyml]).
- **Sidecars (`externalBin`) are not the right tool.** They are executables
  with a `-<target-triple>` suffix ([Tauri sidecar][tauri-sidecar]), and the
  modules are libraries. Use `resources`.

### Where cudart/cuBLAS come from

The ggml CUDA module links `CUDA::cudart CUDA::cublas CUDA::cublasLt`
dynamically. Only `GGML_STATIC` links statically, and even then "CUDA Toolkit
for Windows does not offer a static cublas library"
([ggml-cuda CMakeLists][tcpp-cudacmake]). So on Windows the module always needs
`cudart64_12.dll`, `cublas64_12.dll` and `cublasLt64_12.dll` at load time.
`nvcuda.dll` comes from the driver.

**transcribe-cpp never vendors the CUDA runtime.** Its Windows CUDA workflow
excludes `cudart64_12.dll`, `cublas64_12.dll`, `cublasLt64_12.dll`,
`nvcuda.dll` and `vulkan-1.dll` from the wheel. The runtime "comes from the
nvidia-*-cu12 runtime wheels" ([cuda-windows.yml][tcpp-cudawin]). The
TypeScript binding makes the consumer supply it through
`TRANSCRIBE_CUDA_RUNTIME_DIR` and preloads the DLLs so that the module's
imports resolve ([cuda.ts][tcpp-cudats]).

**License: redistribution is allowed.** The CUDA EULA lets you distribute the
parts listed in Attachment A, in object code, with your application. The
conditions: the application must have "material additional functionality",
"the distributable portions … shall only be accessed by your application",
and your distribution terms "must be consistent with the terms of this
Agreement". Attachment A lists **CUDA Runtime** (`cudart.dll`, Linux
`libcudart.so`) and **cuBLAS** (`cublas.dll`, `cublasLt.dll`, Linux
`libcublas.so`, `libcublasLt.so`), including variants with version numbers in
the name such as `cudart64_90.dll` ([NVIDIA CUDA EULA][nv-eula], v13.5).

**Size (Windows x64, uncompressed, from NVIDIA's redist archives):**

| CUDA | `cudart64_12.dll` | `cublas64_12.dll` | `cublasLt64_12.dll` | Total | Zipped |
|---|---|---|---|---|---|
| 12.9.1 | 0.6 MB | 102.5 MB | **668.7 MB** | ~772 MB | ~550 MB |
| 12.4.1 | — | 100.0 MB | 473.6 MB | ~574 MB | ~391 MB |

Source: zip central directories of `cuda_cudart-windows-x86_64-12.9.79` and
`libcublas-windows-x86_64-12.9.1.4` / `12.4.5.8` on
[developer.download.nvidia.com][nv-redist] (manifest
[redistrib_12.9.1.json][nv-redist-json]).

The CUDA **module itself** is also big. Upstream's `ggml-cuda.dll` for
architectures 75;80;86;89;90 is **261 MB** ([v0.5.2
`windows-x86_64-cuda` bundle][tcpp-release]; arch list in
[pyproject][tcpp-cu12-pyproject]). **That build has no Pascal (sm_61)
code,** so Parsel cannot reuse upstream's prebuilt bundle on the reference
GTX 1080. Parsel must build its own module. When `CMAKE_CUDA_ARCHITECTURES`
is unset and `GGML_NATIVE` is off (which `dynamic-backends` forces), ggml's
default list for CUDA < 13 includes `61-virtual` (PTX, JIT-compiled at first
run) plus several real archs ([ggml-cuda CMakeLists][tcpp-cudacmake],
[transcribe-cpp CMakeLists][tcpp-cmakelists]). The #7 prototype built with
`CMAKE_CUDA_ARCHITECTURES=61` and measured 776 ms. Passing
`TRANSCRIBE_CMAKE_ARGS=-DCMAKE_CUDA_ARCHITECTURES=61-real;…` is the supported
escape hatch ([sys README][tcpp-sys-readme]). **The module size for `61-real`
alone was not measured.**

### Options

| Option | Installer size | User effort | Notes |
|---|---|---|---|
| **A. Rely on an installed CUDA 12 toolkit** | + CUDA module only | Install CUDA 12.x toolkit (or just the `cudart`+`cublas` sub-packages) | The module's imports resolve through the standard DLL search, which ends with `PATH` ([MS DLL search order][ms-dllsearch]). On the reference machine, the CUDA 12.6 installer added `…\CUDA\v12.6\bin` to the machine `PATH` and set `CUDA_PATH` (observed locally; NVIDIA's guide documents `CUDA_PATH` but not the `PATH` entry ([NVIDIA Windows guide][nv-wininstall])). The driver alone is not enough: "The driver and toolkit must be installed for CUDA to function" ([same][nv-wininstall]). A user with only CUDA 13 gets `cudart64_13.dll`, so the module is skipped and Vulkan is used |
| **B. Optional in-app download** | + CUDA module only | One click in settings | Fetch `cudart` + `libcublas` archives from NVIDIA's redist server ([redist JSON][nv-redist-json]) into the app data dir. Before `init_backends`, preload them by absolute path. The loaded-module list is checked before the search path ([MS DLL search order][ms-dllsearch]), which is exactly what `cuda.ts` does ([cuda.ts][tcpp-cudats]). ~390–550 MB download. Fits with the model downloader (#14). *License fit of a client-side download not reviewed* |
| **C. Bundle in the installer** | +574–772 MB | none | Allowed by the EULA (Attachment A). Too big for a dictation tool. The EULA term "consistent with the terms of this Agreement" needs a look next to an MIT/OSS license |
| **D. Vulkan-only** | smallest | none | Always works. 1853 ms on the reference GPU leaves ~150 ms of budget (#7 results) |

Linux CUDA is harder. Modules are `dlopen`ed, so `libcudart.so.12` must be on
the loader path. NVIDIA's guide says that for runfile installs
`LD_LIBRARY_PATH` "needs to contain" `…/lib64` ([NVIDIA Linux guide][nv-linuxinstall]),
but GUI apps don't inherit shell environment from dotfiles
([Tauri AppImage][tauri-appimage]). Recommendation: **Linux ships Vulkan-only
in v1**, and CUDA on Linux waits for a request.

## 3. Native dependencies

### WebView2 (Windows)

`bundle.windows.webviewInstallMode`
([Tauri Windows installer][tauri-win]):

| Mode | Installer delta | Internet | Note |
|---|---|---|---|
| `downloadBootstrapper` | 0 MB | yes | **Default** |
| `embedBootstrapper` | ~1.8 MB | yes | Better Windows 7 compatibility |
| `offlineInstaller` | ~127 MB | no | |
| `fixedRuntime` | ~180 MB | no | |
| `skip` | 0 MB | — | App "WILL NOT work" without the runtime |

WebView2 "is distributed as part of the operating system" on Windows 10 (April
2018+) and 11 ([Tauri][tauri-win]). **Keep the default.**

### WebKitGTK and appindicator (Linux)

See the table in section 1. CI needs `libwebkit2gtk-4.1-dev
libappindicator3-dev librsvg2-dev patchelf` ([tauri-action README][tauri-action]).
Pick **Ayatana** at build time (`TAURI_LINUX_AYATANA_APPINDICATOR=1`), because
it is the maintained one in current Debian/Ubuntu *(maintenance status not
verified from a primary source)*. The deb `Depends` then follows
automatically.

### Vulkan

- Windows: the loader `vulkan-1.dll` "is generally installed … as part of
  driver installation". If one must be shipped, ship the Vulkan Runtime
  installer, not the DLL ([Vulkan-Loader docs][vk-loader]).
  `transcribe-cpp` excludes `vulkan-1.dll` from its own packages
  ([cuda-windows.yml][tcpp-cudawin]).
- Linux: `libvulkan.so.1` comes from the package manager
  ([Vulkan-Loader docs][vk-loader]), and the ICD (Mesa / NVIDIA driver) comes
  from the system. With no loader or driver, the Vulkan module fails to load
  and CPU is used (degradation contract above).
- Building the Vulkan backend needs the Vulkan SDK (glslc) on the build host
  ([transcribe-cpp README][tcpp-readme-backends]).

## 4. Autostart (`tauri-plugin-autostart`)

Per-OS behaviour (plugin v2.7.0, on top of `auto-launch` 0.6):

- **Windows:** registry value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`,
  plus `…\Explorer\StartupApproved\Run` for the Task Manager status
  ([auto-launch README][autolaunch]). It is per-user, which fits a
  `currentUser` NSIS install.
- **macOS:** the default `MacosLauncher::LaunchAgent` writes a plist to
  `~/Library/LaunchAgents`. `AppleScript` adds a login item through System
  Events instead ([plugin lib.rs][autostart-src]). Login items are managed
  under System Settings → General → Login Items & Extensions
  ([Apple][apple-loginitems]).
- **Linux:** XDG autostart `.desktop` file in `~/.config/autostart/`
  ([auto-launch README][autolaunch]). For an AppImage the plugin registers the
  `$APPIMAGE` path ([plugin lib.rs][autostart-src]), so **moving the AppImage
  breaks autostart**.
- Nothing is enabled by default. The app must call `enable()`, and the
  permissions `autostart:allow-enable|disable|is-enabled` are in the default
  set ([Tauri autostart][tauri-autostart]).

**Recommendation: do not enable it silently. Ask once at first run, with a
pre-checked "Avvia all'accesso" box, and keep the setting in the settings
window.** Rationale:

1. A hotkey tool is useless if it isn't running, so most users will want it.
   That argues for pre-checking it.
2. But a resident Engine costs memory. #7 measured ~140 MB private for
   WebView2 at idle, and the model adds about a GB of VRAM if it is preloaded.
   Starting at login without asking is a surprise.
3. Registering at install time would need installer-side code in NSIS/deb,
   and macOS has no installer step. A first-run prompt is the same on all
   three OSes.
4. The AppImage path issue and the per-update TCC re-grant on macOS mean the
   user should know that autostart exists, so they can fix it.

## 5. Unsigned apps: what users see

### Windows

- **SmartScreen** checks downloaded files against a list of "well known and
  downloaded frequently" files. If a file isn't on it, SmartScreen "shows a
  warning, advising caution". Reputation also covers "the digital signature
  used to sign a file" ([Microsoft SmartScreen][ms-smartscreen]). An unsigned,
  rarely downloaded `setup.exe` therefore always triggers it. The dialog
  wording "**Windows protected your PC** → **More info** → **Run anyway**" is
  widely documented, but **I found no Microsoft page that shows it**. Verify
  it with a screenshot on first release.
- **Smart App Control** (Windows 11): "Malware, Potentially Unwanted Apps
  (PUA), and unknown, unsigned code are blocked by default". In enforcement
  mode, "Apps cannot be run unless they are recognized by Microsoft's app
  intelligence services, or they are signed with a trusted certificate"
  ([Microsoft SAC][ms-sac]). There is **no per-app override** on that page.
  Users with SAC "On" must turn it off (Windows Security → App & browser
  control) to run Parsel. *Whether it can be turned back on without a reset
  was not verified.*
- For an unsigned app, Microsoft's documented remedy for a false positive is
  submitting the file to Microsoft ([SmartScreen][ms-smartscreen]).

### macOS (15 Sequoia and later)

- "In macOS Sequoia, users will no longer be able to Control-click to override
  Gatekeeper when opening software that isn't signed correctly or notarized.
  They'll need to visit System Settings > Privacy & Security"
  ([Apple developer news, 2024-08-06][apple-sequoia]).
- Flow: open the app → alert (Apple's example: "Apple cannot check 'Example
  App' for malicious software", with **Move to Trash** / **Done**)
  ([Apple support 102445][apple-102445]) → System Settings → Privacy &
  Security → **Open Anyway** → enter login password → **Open**. "This button
  is available for about an hour after you try to open the app"
  ([Mac User Guide][apple-unknown-dev]).
- Terminal alternative: `xattr -dr com.apple.quarantine /Applications/Parsel.app`.
  This removes the quarantine attribute that triggers the first-launch check.
  *Standard `xattr(1)` usage. I found no Apple web page that documents this
  exact bypass.*
- Gatekeeper may open quarantined apps "from randomized, read-only locations"
  ([Apple Platform Security][apple-gatekeeper]). Tell users to drag the app to
  `/Applications` **before** the first launch.
- A **completely unsigned** arm64 app does not run at all
  ([Apple][apple-bigsur]). With an ad-hoc signature the user goes through the
  Open Anyway flow ([Tauri][tauri-macsign]).

### How to document it

One "Install" section per OS in the README, with screenshots and the exact
clicks:

- Windows: SmartScreen steps, and the Smart App Control caveat.
- macOS: drag to Applications, open once, Privacy & Security → Open Anyway
  within an hour; `xattr` one-liner as the fallback; re-grant Accessibility
  and Microphone after each update.
- Linux: `sudo apt install ./parsel_*.deb`, or `chmod +x` the AppImage plus
  the `libfuse2` hint.

Each GitHub release should publish SHA-256 checksums, which partly makes up
for the missing signatures.

## 6. CI (GitHub Actions)

- **Runners** (public repos): `windows-latest`/`windows-2025` x64,
  `ubuntu-22.04`/`ubuntu-24.04` x64 (and `-arm`), `macos-latest`/`macos-15`/`macos-26`
  arm64, `macos-15-intel`/`macos-26-intel` x64. **No standard runner has a
  GPU.** GPU runners are larger runners for Team/Enterprise plans only
  ([GitHub runners][gh-runners]).
- **tauri-action:** the README matrix is `macos-latest` with
  `--target aarch64-apple-darwin` and `--target x86_64-apple-darwin`,
  `ubuntu-22.04` and `windows-latest`, plus an apt step for
  `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf xdg-utils`.
  Omit `tagName`/`releaseName`/`releaseId` to only build, or set
  `uploadWorkflowArtifacts` ([tauri-action][tauri-action]).
- **Linux on `ubuntu-22.04`** for the glibc floor ([Tauri deb][tauri-deb]).
  Install the Vulkan SDK from LunarG's apt repo, as Handy does
  ([Handy build.yml][handy-buildyml]). Then apply Handy's pre-build +
  `LD_LIBRARY_PATH` step for linuxdeploy, and the
  `LINUXDEPLOY_EXCLUDED_LIBRARIES` exclusion.
- **Windows CUDA 12.x:** `Jimver/cuda-toolkit` (Windows and Linux; `method:
  network` with `sub-packages`) ([Jimver README][jimver]). `transcribe-cpp`'s
  own workflow pins `Jimver/cuda-toolkit@v0.2.35` with `cuda: "12.9.0"`,
  `sub-packages: ["nvcc","cudart","cublas","cublas_dev","nvml_dev","thrust","visual_studio_integration"]`,
  caches off. It installs the LunarG Vulkan SDK in the same job and runs
  under `ilammy/msvc-dev-cmd` with Ninja ([cuda-windows.yml][tcpp-cudawin]).
  It runs only on tags/dispatch, because "nvcc over ggml-cuda × 5 arches is
  the heaviest build" ([same][tcpp-cudawin]). Building for `sm_61` only
  should be much faster. *Not measured.* #7 also found that the CUDA
  installer did not add MSBuild integration, and that `-G Ninja` from
  `vcvars64` works, which matches the upstream workflow.
- Linux CUDA (if ever): NVIDIA's `nvidia/cuda:12.x-devel` containers or
  Jimver with `method: network`. Not needed for v1.
- **macOS:** `macos-latest` arm64, `--target aarch64-apple-darwin`,
  `signingIdentity: "-"` in config, and no Apple secrets.
- **Smoke test without a GPU:** like transcribe-cpp's "GPU-less smoke"
  ([cuda-windows.yml][tcpp-cudawin]), run the packaged app's engine
  self-check. Assert that the CPU device registers and that the CUDA and
  Vulkan modules are "quietly absent". Real CUDA fallback is checked by hand
  on the reference machine, per ADR 0001.

## Recommendation

1. **Windows x64:** NSIS `currentUser`, `webviewInstallMode` default. Ship
   `transcribe-libs/` (libtranscribe, ggml, the CPU variants, ggml-vulkan,
   **ggml-cuda built for `61-real` + a PTX arch for newer GPUs**, and
   `msvcp140`/`vcruntime140`) next to the exe. Call `init_backends_default()`.
   **Do not bundle cudart/cuBLAS.** CUDA activates when a CUDA 12 toolkit is
   installed (on `PATH`); otherwise Vulkan runs. In v1, show the active
   backend in settings, with a hint "install CUDA 12.x for ~2× speed on
   NVIDIA". Option B (in-app runtime download) is a follow-up ticket.
2. **macOS:** `.dmg` of an ad-hoc signed `.app` (`signingIdentity: "-"`),
   aarch64 only, `metal` static. Hardened runtime with the `audio-input`
   entitlement (as Handy does), or hardened runtime off.
3. **Linux X11:** `.deb` (built on Ubuntu 22.04, Ayatana tray, `libvulkan1`
   in `depends`) plus an AppImage with the Vulkan loader excluded. Vulkan +
   CPU only.
4. **Autostart:** first-run checkbox, pre-checked, never silent. Toggle in
   settings.
5. **Docs:** a per-OS "Install" README section covering SmartScreen, Smart
   App Control, Gatekeeper Open Anyway / `xattr`, TCC re-grant after updates
   and `libfuse2`, plus SHA-256 checksums in each release.
6. **CI:** one `tauri-action` workflow with the matrix `windows-latest`
   (+ Jimver CUDA 12.x + Vulkan SDK), `macos-latest` (aarch64) and
   `ubuntu-22.04`. Release on tags. GPU-less smoke test.

## Open questions

- Size of `ggml-cuda.dll` built for `61-real` (plus one PTX arch). Does PTX
  JIT on newer GPUs cost a noticeable first-run delay? Measure in the first
  implementation ticket.
- Does an app built with CUDA 12.9 headers run against an *older* installed
  12.x runtime (e.g. the reference machine's 12.6)? NVIDIA's minor version
  compatibility page covers newer drivers, not older runtimes
  ([NVIDIA minor version compat][nv-minorcompat]). Safest: build with the
  oldest 12.x we expect (e.g. 12.4), or ship option B with a matching
  version.
- Option B: is a client-side download of NVIDIA's redist archives fine under
  the EULA for an OSS app? Read Attachment A and §1.1.2 item 5 with care. Not
  legal advice.
- Windows SmartScreen dialog text and Smart App Control re-enable
  behaviour: verify on a clean Windows 11 VM.
- macOS: does the hardened runtime + ad-hoc signature + `audio-input`
  entitlement give working microphone access, and do TCC grants survive a
  rebuild? Fold into #11/#17 (needs a Mac).
- Linux: `linux-ksni` vs Ayatana for the tray under X11 desktops (#11).

## Sources

[adr-0001]: https://github.com/One946/Parsel/blob/decision/stack/docs/adr/0001-transcribe-cpp-engine-runtime.md
[tauri-win]: https://v2.tauri.app/distribute/windows-installer/
[tauri-nsi]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi
[tauri-wxs]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/msi/main.wxs
[tauri-updater]: https://v2.tauri.app/plugin/updater/
[tauri-dmg]: https://v2.tauri.app/distribute/dmg/
[tauri-macsign]: https://v2.tauri.app/distribute/sign/macos/
[tauri-config]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-utils/src/config.rs
[tauri-deb]: https://v2.tauri.app/distribute/debian/
[tauri-appimage]: https://v2.tauri.app/distribute/appimage/
[tauri-cli-rs]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-cli/src/interface/rust.rs
[tauri-env]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-cli/ENVIRONMENT_VARIABLES.md
[tauri-linuxdeploy]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/linux/appimage/linuxdeploy.rs
[tauri-platform]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-utils/src/platform.rs
[tauri-librs]: https://github.com/tauri-apps/tauri/blob/dev/crates/tauri/src/lib.rs
[tauri-sidecar]: https://v2.tauri.app/develop/sidecar/
[tauri-autostart]: https://v2.tauri.app/plugin/autostart/
[tauri-action]: https://github.com/tauri-apps/tauri-action
[autostart-src]: https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/autostart/src/lib.rs
[autolaunch]: https://github.com/zzzgydi/auto-launch
[tcpp-readme-pack]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/README.md#packaging-a-distributable-shared--dynamic-backends
[tcpp-readme-backends]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/README.md#backends
[tcpp-sys-readme]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/sys/README.md
[tcpp-backend]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/src/backend.rs
[tcpp-cpp]: https://github.com/handy-computer/transcribe.cpp/blob/main/src/transcribe.cpp
[tcpp-dl]: https://github.com/handy-computer/transcribe.cpp/blob/main/ggml/src/ggml-backend-dl.cpp
[tcpp-install]: https://github.com/handy-computer/transcribe.cpp/blob/main/cmake/transcribe-install.cmake
[tcpp-cmakelists]: https://github.com/handy-computer/transcribe.cpp/blob/main/CMakeLists.txt
[tcpp-cudacmake]: https://github.com/handy-computer/transcribe.cpp/blob/main/ggml/src/ggml-cuda/CMakeLists.txt
[tcpp-cudawin]: https://github.com/handy-computer/transcribe.cpp/blob/main/.github/workflows/cuda-windows.yml
[tcpp-cudats]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/typescript/src/cuda.ts
[tcpp-cu12-pyproject]: https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/python-native-cu12/pyproject.toml
[tcpp-release]: https://github.com/handy-computer/transcribe.cpp/releases/tag/v0.5.2
[handy-conf]: https://github.com/cjpais/Handy/blob/main/src-tauri/tauri.conf.json
[handy-winconf]: https://github.com/cjpais/Handy/blob/main/src-tauri/tauri.windows.conf.json
[handy-cargo]: https://github.com/cjpais/Handy/blob/main/src-tauri/Cargo.toml
[handy-buildrs]: https://github.com/cjpais/Handy/blob/main/src-tauri/build.rs
[handy-buildyml]: https://github.com/cjpais/Handy/blob/main/.github/workflows/build.yml
[nv-eula]: https://docs.nvidia.com/cuda/eula/index.html
[nv-redist]: https://developer.download.nvidia.com/compute/cuda/redist/
[nv-redist-json]: https://developer.download.nvidia.com/compute/cuda/redist/redistrib_12.9.1.json
[nv-wininstall]: https://docs.nvidia.com/cuda/cuda-installation-guide-microsoft-windows/index.html
[nv-linuxinstall]: https://docs.nvidia.com/cuda/cuda-installation-guide-linux/index.html
[nv-minorcompat]: https://docs.nvidia.com/deploy/cuda-compatibility/minor-version-compatibility.html
[ms-dllsearch]: https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-search-order
[ms-smartscreen]: https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/
[ms-sac]: https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview
[vk-loader]: https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderApplicationInterface.md
[appimage-fuse]: https://docs.appimage.org/user-guide/troubleshooting/fuse.html
[apple-bigsur]: https://developer.apple.com/documentation/macos-release-notes/macos-big-sur-11_0_1-universal-apps-release-notes
[apple-audio-ent]: https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.device.audio-input
[apple-sequoia]: https://developer.apple.com/news/?id=saqachfa
[apple-102445]: https://support.apple.com/en-us/102445
[apple-unknown-dev]: https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unknown-developer-mh40616/mac
[apple-gatekeeper]: https://support.apple.com/guide/security/gatekeeper-and-runtime-protection-sec5599b66df/web
[apple-loginitems]: https://support.apple.com/guide/mac-help/change-login-items-extensions-settings-mtusr003/mac
[gh-runners]: https://docs.github.com/en/actions/reference/runners/github-hosted-runners
[jimver]: https://github.com/Jimver/cuda-toolkit

All links above are the sources cited inline. Source files were read at their
default branch HEAD on 2026-11-30 (transcribe.cpp `af4ea6d`, Handy `e95d488`,
tauri `dev` `4bcbccec`). Handy is cited as prior art (what a shipping Tauri +
transcribe-cpp app does), not as an authority on the platforms. CUDA DLL sizes
were read from the zip central directories of NVIDIA's redist archives.
