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
            let key = signing_key(&flag(&args, "--key").context("--key <seed-hex|@file> is required")?)?;
            let path = args.last().context("manifest path required")?;
            let bytes = std::fs::read(path).with_context(|| format!("reading {path}"))?;
            let sig = key.sign(&update_message(&bytes));
            let out = format!("{path}.sig");
            std::fs::write(&out, base64::engine::general_purpose::STANDARD.encode(sig.to_bytes()))?;
            eprintln!("wrote {out}");
        }
        other => bail!("unknown command {other:?}"),
    }
    Ok(())
}

/// Update manifests are signed over a domain-separated message.
fn update_message(manifest: &[u8]) -> Vec<u8> {
    let mut msg = b"SAYZAP-UPDATE-V1".to_vec();
    msg.extend_from_slice(manifest);
    msg
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn signing_key(spec: &str) -> Result<SigningKey> {
    let hex_text = match spec.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?,
        None => spec.to_owned(),
    };
    // A `keypair` JSON file, or a file/argument with the bare hex seed.
    let from_json = serde_json::from_str::<serde_json::Value>(&hex_text)
        .ok()
        .and_then(|v| v["private_seed_hex"].as_str().map(str::to_owned));
    let hex_text = from_json.unwrap_or_else(|| {
        hex_text
            .lines()
            .map(str::trim)
            .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned)
            .unwrap_or(hex_text)
    });
    let bytes = hex::decode(hex_text.trim()).context("expected a 64-character hex seed")?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| anyhow::anyhow!("expected a 32-byte (64-char hex) seed"))?;
    Ok(SigningKey::from_bytes(&arr))
}
