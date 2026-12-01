//! `sayzap-keygen`: developer tool for license and update-manifest keys.
//!
//! ```text
//! sayzap-keygen keypair                       # new Ed25519 keypair (hex seed + public key)
//! sayzap-keygen vector                        # deterministic test vector (docs/license-test-vector.json)
//! sayzap-keygen sign --key <seed-hex|@file> --email a@b.c [--live] [--major 1] [--seats 3]
//! sayzap-keygen verify --pub <hex> <license-key>
//! sayzap-keygen sign-manifest --key <seed-hex|@file> <manifest.json>   # writes manifest.json.sig
//! ```
//!
//! Private keys are 32-byte seeds in hex. `@path` reads one from a file. Never commit them.

use anyhow::{Context, Result, bail};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use rand_core::OsRng;
use sayzap_license::License;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("usage: sayzap-keygen keypair | vector | sign … | verify … | sign-manifest …");
        std::process::exit(2);
    };
    match cmd.as_str() {
        "keypair" => {
            let key = SigningKey::generate(&mut OsRng);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "private_seed_hex": hex::encode(key.to_bytes()),
                    "public_key_hex": hex::encode(key.verifying_key().to_bytes()),
                }))?
            );
        }
        "vector" => {
            let seed: [u8; 32] = core::array::from_fn(|i| i as u8);
            let key = SigningKey::from_bytes(&seed);
            let lic = License {
                major: 1,
                test: true,
                issued_at: 1_764_547_200,
                license_id: 0x0123_4567_89AB_CDEF,
                seats: 3,
                email: "buyer@example.com".into(),
            };
            let text = lic.sign(&key)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "comment": "Shared test vector for docs/license-format.md. Seed is bytes 0..32; never use it for real keys.",
                    "seed_hex": hex::encode(seed),
                    "public_key_hex": hex::encode(key.verifying_key().to_bytes()),
                    "license": {
                        "major": lic.major,
                        "test": lic.test,
                        "issued_at": lic.issued_at,
                        "license_id_hex": format!("{:016x}", lic.license_id),
                        "seats": lic.seats,
                        "email": lic.email,
                    },
                    "key": text,
                    "deep_link": sayzap_license::deep_link(&text),
                }))?
            );
        }
        "sign" => {
            let key = signing_key(&flag(&args, "--key").context("--key <seed-hex|@file> is required")?)?;
            let email = flag(&args, "--email").context("--email is required")?;
            let lic = License {
                major: flag(&args, "--major").map(|m| m.parse()).transpose()?.unwrap_or(1),
                test: !args.iter().any(|a| a == "--live"),
                issued_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as u32,
                license_id: rand_u64(),
                seats: flag(&args, "--seats").map(|m| m.parse()).transpose()?.unwrap_or(3),
                email,
            };
            let text = lic.sign(&key)?;
            println!("{text}");
            eprintln!("deep link: {}", sayzap_license::deep_link(&text));
        }
        "verify" => {
            let public = flag(&args, "--pub").context("--pub <hex> is required")?;
            let key = sayzap_license::public_key_from_hex(&public).context("bad public key")?;
            let text = args.last().context("license key required")?;
            match sayzap_license::verify(text, &key, 1) {
                Ok(lic) => println!("valid: {lic:?} ({})", lic.short_id()),
                Err(e) => bail!("invalid: {e}"),
            }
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

/// Update manifests are signed over a domain-separated message, like licenses.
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
    let from_json = serde_json::from_str::<serde_json::Value>(&hex_text).ok().and_then(|v| v["private_seed_hex"].as_str().map(str::to_owned));
    let hex_text = from_json.unwrap_or_else(|| {
        hex_text
            .lines()
            .map(str::trim)
            .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned)
            .unwrap_or(hex_text)
    });
    sayzap_license::signing_key_from_hex(&hex_text).context("expected a 64-character hex seed")
}

fn rand_u64() -> u64 {
    use rand_core::RngCore;
    OsRng.next_u64()
}
