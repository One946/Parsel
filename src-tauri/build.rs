//! Stages the Motore's shared libraries and backend modules for Tauri.
//!
//! With `dynamic-backends`, `transcribe-cpp` builds the transcribe library and
//! one module per backend (CPU tiers, Vulkan, CUDA) as separate files. They
//! must sit next to the executable, where `init_backends_default()` looks for
//! them. This copies them into `transcribe-libs/`, which the per-OS Tauri
//! configs list as resources (copied next to the exe in dev and in bundles).
//! macOS links Metal statically: nothing to stage there.
//!
//! On Windows the modules link the VC++ runtime dynamically (`/MD`), so its
//! DLLs are staged app-local next to them (#16, #29): Windows 10/11 ship the
//! UCRT but not necessarily `msvcp140`/`vcruntime140`.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn main() {
    stage_transcribe_libs();
    tauri_build::build()
}

fn stage_transcribe_libs() {
    println!("cargo:rerun-if-env-changed=DEP_TRANSCRIBE_CPP_RUNTIME_DIR");
    println!("cargo:rerun-if-env-changed=DEP_TRANSCRIBE_CPP_MODULE_DIR");
    let Some(runtime_dir) = env::var_os("DEP_TRANSCRIBE_CPP_RUNTIME_DIR") else {
        return; // static build
    };
    let dest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("transcribe-libs");
    // Start clean so a module from an earlier build (e.g. CUDA) cannot linger.
    let _ = fs::remove_dir_all(&dest);
    fs::create_dir_all(&dest).unwrap();

    let runtime_dir = PathBuf::from(runtime_dir);
    assert!(
        copy_libs(&runtime_dir, &dest) > 0,
        "no runtime libraries in {}",
        runtime_dir.display()
    );
    if let Some(module_dir) = env::var_os("DEP_TRANSCRIBE_CPP_MODULE_DIR") {
        let module_dir = PathBuf::from(module_dir);
        if module_dir != runtime_dir {
            assert!(
                copy_libs(&module_dir, &dest) > 0,
                "no backend modules in {}",
                module_dir.display()
            );
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        stage_vc_runtime(&dest);
    }
}

/// The VC++ runtime DLLs that `transcribe` and every ggml module import.
const VC_RUNTIME: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// Copies the VC++ runtime from the MSVC environment's redist folder
/// (`%VCToolsRedistDir%x64\Microsoft.VC14x.CRT`). Windows builds already need
/// that environment (`scripts\msvc.cmd` locally, `ilammy/msvc-dev-cmd` in CI).
fn stage_vc_runtime(dest: &Path) {
    println!("cargo:rerun-if-env-changed=VCToolsRedistDir");
    let redist = env::var_os("VCToolsRedistDir")
        .map(PathBuf::from)
        .expect("VCToolsRedistDir is not set: build from the MSVC environment (scripts\\msvc.cmd)");
    let arch = redist.join("x64");
    let crt = fs::read_dir(&arch)
        .unwrap_or_else(|e| panic!("read {}: {e}", arch.display()))
        .map(|entry| entry.unwrap().path())
        .find(|p| {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            name.starts_with("Microsoft.VC") && name.ends_with(".CRT")
        })
        .unwrap_or_else(|| panic!("no Microsoft.VC*.CRT folder in {}", arch.display()));
    for name in VC_RUNTIME {
        let src = crt.join(name);
        fs::copy(&src, dest.join(name)).unwrap_or_else(|e| panic!("copy {}: {e}", src.display()));
    }
}

/// Copies shared libraries by name, keeping Linux SONAME files
/// (`libfoo.so.0`). `fs::copy` follows symlinks. Returns how many it copied.
fn copy_libs(src: &Path, dest: &Path) -> usize {
    let mut n = 0;
    for entry in fs::read_dir(src).unwrap_or_else(|e| panic!("read {}: {e}", src.display())) {
        let path = entry.unwrap().path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let is_lib = name.ends_with(".dll")
            || name.ends_with(".dylib")
            || name.ends_with(".so")
            || name.contains(".so.");
        if is_lib {
            fs::copy(&path, dest.join(name)).unwrap();
            n += 1;
        }
    }
    n
}
