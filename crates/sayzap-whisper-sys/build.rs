//! Compiles the vendored whisper.cpp against the ggml headers of the pinned llama-cpp-sys-2.
//!
//! ggml itself is built and linked by llama-cpp-sys-2 (this crate depends on it, so its archives
//! come after ours on the link line and resolve whisper's ggml references). One ggml means one
//! set of GPU kernels, one device context and one binary for both speech and the cleanup LLM.

use std::env;
use std::path::{Path, PathBuf};

fn emit_rerun_tree(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            emit_rerun_tree(&path);
        } else {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let whisper = manifest.join("vendor/whisper.cpp");
    let ggml_include = manifest.join("vendor/ggml-include");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    emit_rerun_tree(&whisper.join("include"));
    emit_rerun_tree(&whisper.join("src"));
    emit_rerun_tree(&ggml_include);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=LLAMA_STATIC_CRT");

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include(whisper.join("include"))
        .include(whisper.join("src"))
        .include(&ggml_include)
        .define("WHISPER_VERSION", "\"1.9.6\"")
        .define("NDEBUG", None)
        .file(whisper.join("src/whisper.cpp"))
        .file(whisper.join("src/aneforge/whisper-aneforge.cpp"))
        .warnings(false)
        // Speech must be fast even in debug builds of the app.
        .opt_level(3)
        .debug(false);

    if env::var_os("CARGO_FEATURE_METAL").is_some() && target_os == "macos" {
        // whisper.cpp pads its KV cache for Metal's flash attention when this is set (ggml's CMake
        // exports it to dependents when GGML_METAL is on).
        build.define("GGML_USE_METAL", None);
    }
    if env::var_os("CARGO_FEATURE_DYNAMIC_BACKENDS").is_some() {
        // ggml is a shared library in this configuration: import its symbols.
        build.define("GGML_SHARED", None);
        build.define("GGML_BACKEND_SHARED", None);
    }
    if target_os == "windows" {
        build.define("_CRT_SECURE_NO_WARNINGS", None);
        build.define("NOMINMAX", None);
        if target_env == "msvc" {
            build.flag("/utf-8");
            build.flag("/EHsc");
            build.flag("/bigobj");
            // Match llama-cpp-sys-2's CRT choice (it builds with the static CRT only when asked).
            if env::var("LLAMA_STATIC_CRT").map(|v| v == "1" || v == "true").unwrap_or(false) {
                build.static_crt(true);
            }
        }
    }
    build.compile("sayzap_whisper");
}
