//! With runtime-loaded ggml backends the engine links ggml/llama as shared libraries that ship
//! next to it, so point the dynamic loader at the executable's own directory.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // ggml's Metal code uses `@available(...)` checks; with an older deployment target they
        // call `__isPlatformVersionAtLeast` from clang's runtime, which rustc's `-nodefaultlibs`
        // link leaves out.
        if let Ok(out) = std::process::Command::new("xcrun").args(["clang", "--print-runtime-dir"]).output() {
            let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !dir.is_empty() && std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
                println!("cargo:rustc-link-search=native={dir}");
                println!("cargo:rustc-link-lib=static=clang_rt.osx");
            }
        }
    }
    if std::env::var_os("CARGO_FEATURE_DYNAMIC_BACKENDS").is_none() {
        return;
    }
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,@executable_path"),
        Ok("linux") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN"),
        _ => {} // Windows looks next to the .exe already.
    }
}
