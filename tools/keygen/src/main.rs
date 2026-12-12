//! `sayzap-keygen`: developer tool for update-manifest signing keys.
//!
//! ```text
//! sayzap-keygen keypair                                              # new Ed25519 keypair (hex seed + public key)
//! sayzap-keygen sign-manifest --key <seed-hex|@file> <manifest.json> # writes manifest.json.sig
//! ```
//!
//! Private keys are 32-byte seeds in hex. `@path` reads one from a file. Never commit them.

use anyhow::{Context, Result, bail};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("usage: sayzap-keygen keypair | sign-manifest --key <seed-hex|@file> <manifest.json>");
        std::process::exit(2);
    };
    match cmd.as_str() {
        "keypair" => {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("CSPRNG failed: {e}"))?;
            let key = SigningKey::from_bytes(&seed);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "private_seed_hex": hex::encode(key.to_bytes()),
                    "public_key_hex": hex::encode(key.verifying_key().to_bytes()),
                }))?
            );
        }
        "sign-manifest" => {
            let (key_spec, path) = parse_sign_args(&args[1..])?;
            let key = signing_key(&key_spec)?;
            let bytes = std::fs::read(&path).with_context(|| format!("reading {path}"))?;
            let sig = key.sign(&update_message(&bytes));
            let out = format!("{path}.sig");
            std::fs::write(&out, base64::engine::general_purpose::STANDARD.encode(sig.to_bytes()))?;
            eprintln!("wrote {out}");
        }
        other => bail!("unknown command {other:?}"),
    }
    Ok(())
}

fn parse_sign_args(args: &[String]) -> Result<(String, String)> {
    let mut key_spec: Option<String> = None;
    let mut path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--key" {
            let val = args.get(i + 1).context("--key requires a value")?;
            key_spec = Some(val.clone());
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--key=") {
            key_spec = Some(val.to_owned());
            i += 1;
        } else if args[i].starts_with('-') {
            bail!("unknown option {:?}", args[i]);
        } else if path.is_none() {
            path = Some(args[i].clone());
            i += 1;
        } else {
            bail!("unexpected extra argument {:?}", args[i]);
        }
    }
    let key_spec = key_spec.context("--key <seed-hex|@file> is required")?;
    let path = path.context("manifest path is required")?;
    Ok((key_spec, path))
}

/// Update manifests are signed over a domain-separated message.
fn update_message(manifest: &[u8]) -> Vec<u8> {
    const PREFIX: &[u8] = b"SAYZAP-UPDATE-V1";
    let mut msg = Vec::with_capacity(PREFIX.len() + manifest.len());
    msg.extend_from_slice(PREFIX);
    msg.extend_from_slice(manifest);
    msg
}

fn signing_key(spec: &str) -> Result<SigningKey> {
    let raw = match spec.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?,
        None => spec.to_owned(),
    };
    // A `keypair` JSON file, or a file/argument with the bare hex seed.
    let hex_text = if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
        if let Some(seed) = v.get("private_seed_hex").and_then(|s| s.as_str()) {
            seed.to_owned()
        } else {
            bail!("JSON key input is missing \"private_seed_hex\"");
        }
    } else {
        raw.lines()
            .map(str::trim)
            .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned)
            .unwrap_or(raw)
    };
    let bytes = hex::decode(hex_text.trim()).context("expected a 64-character hex seed")?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| anyhow::anyhow!("expected a 32-byte (64-char hex) seed"))?;
    Ok(SigningKey::from_bytes(&arr))
}
