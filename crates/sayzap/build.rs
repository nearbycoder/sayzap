//! Windows: embed the app icon and version info in sayzap.exe.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/icons/sayzap.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icons/sayzap.ico");
        res.set("ProductName", "Sayzap");
        res.set("FileDescription", "Sayzap — on-device dictation");
        res.set("CompanyName", "nearbycoder");
        res.set("LegalCopyright", "© 2026 nearbycoder and contributors (MIT)");
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't embed the Windows icon: {e}");
        }
    }
}
