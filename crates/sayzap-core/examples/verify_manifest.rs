//! Verifies an update manifest and its signature with the key compiled into this build, exactly
//! as the app does: `cargo run -p sayzap-core --example verify_manifest -- update-manifest.json`
fn main() {
    let path = std::env::args().nth(1).expect("usage: verify_manifest <update-manifest.json>");
    let bytes = std::fs::read(&path).expect("read manifest");
    let sig = std::fs::read_to_string(format!("{path}.sig")).expect("read signature");
    match sayzap_core::updates::verify(&bytes, &sig, &sayzap_core::updates::embedded_public_key()) {
        Ok(m) => println!("valid: Sayzap {} ({} assets)", m.version, m.assets.len()),
        Err(e) => {
            eprintln!("INVALID: {e}");
            std::process::exit(1);
        }
    }
}
