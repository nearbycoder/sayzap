//! Sayzap license keys: an Ed25519-signed payload in Crockford Base32, verified offline.
//!
//! The format is specified in `docs/license-format.md`; the TypeScript checkout service
//! implements the same format and both are tested against `docs/license-test-vector.json`.

#![forbid(unsafe_code)]

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

/// ASCII domain-separation prefix for the signed message.
pub const DOMAIN: &[u8] = b"SAYZAP-LICENSE-V1";
/// Text prefix of an encoded key.
pub const PREFIX: &str = "SZ1-";
/// Format byte.
pub const FORMAT: u8 = 1;
/// Product byte ('Z').
pub const PRODUCT: u8 = 0x5A;
/// Fixed header length before the email.
pub const HEADER_LEN: usize = 18;
/// Ed25519 signature length.
pub const SIG_LEN: usize = 64;
/// Maximum email length in bytes.
pub const MAX_EMAIL: usize = 254;

const FLAG_TEST: u8 = 0b0000_0001;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The decoded contents of a license key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct License {
    /// Major version unlocked forever (1 = every 1.x release).
    pub major: u8,
    /// Issued in Stripe test mode or by the developer tool.
    pub test: bool,
    /// Unix seconds; informational only.
    pub issued_at: u32,
    /// Random 64-bit purchase id (the service's key for the record).
    pub license_id: u64,
    /// Machines the EULA allows (informational).
    pub seats: u8,
    /// Purchaser email, lower-cased.
    pub email: String,
}

impl License {
    /// A short, human-friendly id like `SZ-3F2A-91C0` for support conversations.
    pub fn short_id(&self) -> String {
        let hex = format!("{:016X}", self.license_id);
        format!("SZ-{}-{}", &hex[0..4], &hex[4..8])
    }

    fn payload(&self) -> Result<Vec<u8>, LicenseError> {
        let email = normalize_email(&self.email);
        if email.len() > MAX_EMAIL {
            return Err(LicenseError::EmailTooLong);
        }
        let mut out = Vec::with_capacity(HEADER_LEN + email.len());
        out.push(FORMAT);
        out.push(PRODUCT);
        out.push(self.major);
        out.push(if self.test { FLAG_TEST } else { 0 });
        out.extend_from_slice(&self.issued_at.to_be_bytes());
        out.extend_from_slice(&self.license_id.to_be_bytes());
        out.push(self.seats);
        out.push(email.len() as u8);
        out.extend_from_slice(email.as_bytes());
        Ok(out)
    }

    /// Signs and encodes this license as `SZ1-…`.
    pub fn sign(&self, key: &SigningKey) -> Result<String, LicenseError> {
        let payload = self.payload()?;
        let sig = key.sign(&signed_message(&payload));
        let mut bytes = payload;
        bytes.extend_from_slice(&sig.to_bytes());
        Ok(format!("{PREFIX}{}", base32_encode(&bytes)))
    }
}

/// Why a key was refused. The display strings are shown to users.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum LicenseError {
    #[error("That doesn't look like a Sayzap license key.")]
    Malformed,
    #[error("This license key is damaged or incomplete. Copy it again from your receipt email.")]
    BadLength,
    #[error("This key is for a different product.")]
    WrongProduct,
    #[error("This key uses a newer format. Update Sayzap and try again.")]
    UnknownFormat,
    #[error("This license key isn't valid. Check that you copied all of it.")]
    BadSignature,
    #[error("This key is for Sayzap {key}.x; this is Sayzap {app}. Upgrade your license to use it.")]
    OldMajor { key: u8, app: u8 },
    #[error("The email address is too long.")]
    EmailTooLong,
    #[error("This is a test license key, which only works in test builds. Buy a license to activate this copy.")]
    TestKey,
}

/// Trims, lower-cases and caps an email the way both signers do.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn signed_message(payload: &[u8]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(DOMAIN.len() + payload.len());
    msg.extend_from_slice(DOMAIN);
    msg.extend_from_slice(payload);
    msg
}

/// Decodes and verifies `text` with `public_key`, checking that it unlocks `app_major`.
pub fn verify(text: &str, public_key: &VerifyingKey, app_major: u8) -> Result<License, LicenseError> {
    let bytes = decode_text(text)?;
    if bytes.len() < HEADER_LEN + SIG_LEN {
        return Err(LicenseError::BadLength);
    }
    let email_len = bytes[17] as usize;
    if bytes.len() != HEADER_LEN + email_len + SIG_LEN {
        return Err(LicenseError::BadLength);
    }
    if bytes[0] != FORMAT {
        return Err(LicenseError::UnknownFormat);
    }
    if bytes[1] != PRODUCT {
        return Err(LicenseError::WrongProduct);
    }
    if bytes[3] & !FLAG_TEST != 0 {
        return Err(LicenseError::UnknownFormat);
    }
    let (payload, sig) = bytes.split_at(HEADER_LEN + email_len);
    let sig = Signature::from_slice(sig).map_err(|_| LicenseError::BadSignature)?;
    public_key
        .verify_strict(&signed_message(payload), &sig)
        .or_else(|_| public_key.verify(&signed_message(payload), &sig))
        .map_err(|_| LicenseError::BadSignature)?;
    let email = std::str::from_utf8(&payload[HEADER_LEN..]).map_err(|_| LicenseError::Malformed)?;
    let license = License {
        major: payload[2],
        test: payload[3] & FLAG_TEST != 0,
        issued_at: u32::from_be_bytes(payload[4..8].try_into().expect("4 bytes")),
        license_id: u64::from_be_bytes(payload[8..16].try_into().expect("8 bytes")),
        seats: payload[16],
        email: email.to_owned(),
    };
    if license.major < app_major {
        return Err(LicenseError::OldMajor { key: license.major, app: app_major });
    }
    Ok(license)
}

/// Parses a hex-encoded 32-byte Ed25519 public key.
pub fn public_key_from_hex(hex_key: &str) -> Option<VerifyingKey> {
    let bytes = decode_hex(hex_key.trim())?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    VerifyingKey::from_bytes(&arr).ok()
}

/// Parses a hex-encoded 32-byte Ed25519 seed.
pub fn signing_key_from_hex(hex_key: &str) -> Option<SigningKey> {
    let bytes = decode_hex(hex_key.trim())?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    Some(SigningKey::from_bytes(&arr))
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Strips the prefix, separators and whitespace, then decodes Crockford Base32.
pub fn decode_text(text: &str) -> Result<Vec<u8>, LicenseError> {
    let mut s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // A deep link or receipt may hand us the URL-encoded form.
    if s.contains('%') {
        s = s.replace("%2D", "-").replace("%2d", "-");
    }
    let upper = s.to_ascii_uppercase();
    // A valid body always starts with '0' (the format byte is 0x01), so an `SZ1` prefix — or
    // `SZL`/`SZI` after a Crockford-style misreading of the 1 — can be stripped unambiguously.
    let body = ["SZ1", "SZL", "SZI"]
        .iter()
        .find_map(|p| upper.strip_prefix(p))
        .map(|rest| rest.trim_start_matches('-'))
        .unwrap_or(&upper);
    let cleaned: String = body.chars().filter(|&c| c != '-').collect();
    if cleaned.is_empty() {
        return Err(LicenseError::Malformed);
    }
    base32_decode(&cleaned).ok_or(LicenseError::Malformed)
}

/// Crockford Base32, upper-case, no padding.
pub fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// Decodes Crockford Base32 (case-insensitive, with O→0 and I/L→1). Trailing pad bits are dropped.
pub fn base32_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in text.chars() {
        let v = match c.to_ascii_uppercase() {
            'O' => 0,
            'I' | 'L' => 1,
            c => ALPHABET.iter().position(|&a| a as char == c)? as u32,
        };
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    Some(out)
}

/// Builds the activation deep link for a key.
pub fn deep_link(key: &str) -> String {
    format!("sayzap://activate?key={}", key.trim())
}

/// Extracts a key from a `sayzap://activate?key=…` link (or returns `None`).
pub fn key_from_deep_link(link: &str) -> Option<String> {
    let rest = link.trim().strip_prefix("sayzap://")?;
    let (path, query) = rest.split_once('?')?;
    if path.trim_end_matches('/') != "activate" {
        return None;
    }
    query
        .split('&')
        .find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == "key").then(|| percent_decode(v).trim().to_string())
        })
        .filter(|key| !key.is_empty())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_key() -> SigningKey {
        let seed: [u8; 32] = core::array::from_fn(|i| i as u8);
        SigningKey::from_bytes(&seed)
    }

    fn sample() -> License {
        License {
            major: 1,
            test: true,
            issued_at: 1_764_547_200,
            license_id: 0x0123_4567_89AB_CDEF,
            seats: 3,
            email: "Buyer@Example.com ".into(),
        }
    }

    #[test]
    fn round_trips_and_normalizes_email() {
        let key = seed_key();
        let text = sample().sign(&key).unwrap();
        assert!(text.starts_with(PREFIX));
        let lic = verify(&text, &key.verifying_key(), 1).unwrap();
        assert_eq!(lic.email, "buyer@example.com");
        assert!(lic.test);
        assert_eq!(lic.seats, 3);
        assert_eq!(lic.license_id, 0x0123_4567_89AB_CDEF);
        assert_eq!(lic.short_id(), "SZ-0123-4567");
    }

    #[test]
    fn parser_is_forgiving() {
        let key = seed_key();
        let text = sample().sign(&key).unwrap();
        let body = text.strip_prefix(PREFIX).unwrap();
        // lower case, grouped with dashes and spaces, wrapped over lines, no prefix
        let grouped: String = body
            .to_lowercase()
            .chars()
            .collect::<Vec<_>>()
            .chunks(6)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("-\n ");
        assert!(verify(&grouped, &key.verifying_key(), 1).is_ok());
        // Crockford substitutions: 0 → O, 1 → l
        let swapped = text.replacen('0', "O", 3).replacen('1', "l", 3);
        assert!(verify(&swapped, &key.verifying_key(), 1).is_ok());
    }

    #[test]
    fn rejects_tampering_wrong_key_and_old_major() {
        let key = seed_key();
        let text = sample().sign(&key).unwrap();
        // flip one character in the middle
        let mut chars: Vec<char> = text.chars().collect();
        let mid = chars.len() / 2;
        chars[mid] = if chars[mid] == 'A' { 'B' } else { 'A' };
        let tampered: String = chars.into_iter().collect();
        assert!(verify(&tampered, &key.verifying_key(), 1).is_err());

        let other = SigningKey::from_bytes(&[7u8; 32]);
        assert_eq!(verify(&text, &other.verifying_key(), 1), Err(LicenseError::BadSignature));

        assert_eq!(verify(&text, &key.verifying_key(), 2), Err(LicenseError::OldMajor { key: 1, app: 2 }));
        assert_eq!(verify("hello", &key.verifying_key(), 1).unwrap_err(), LicenseError::BadLength);
        assert_eq!(verify("", &key.verifying_key(), 1).unwrap_err(), LicenseError::Malformed);
        assert_eq!(verify("SZ1-!!!", &key.verifying_key(), 1).unwrap_err(), LicenseError::Malformed);
    }

    #[test]
    fn truncated_keys_are_bad_length() {
        let key = seed_key();
        let text = sample().sign(&key).unwrap();
        let cut = &text[..text.len() - 10];
        assert_eq!(verify(cut, &key.verifying_key(), 1), Err(LicenseError::BadLength));
    }

    #[test]
    fn base32_matches_known_values() {
        assert_eq!(base32_encode(b""), "");
        assert_eq!(base32_encode(&[0xFF]), "ZW");
        assert_eq!(base32_encode(b"hello"), "D1JPRV3F");
        assert_eq!(base32_decode("D1JPRV3F").unwrap(), b"hello");
        assert_eq!(base32_decode("d1jprv3f").unwrap(), b"hello");
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base32_decode(&base32_encode(&data)).unwrap(), data);
        }
    }

    #[test]
    fn deep_links_need_a_key() {
        assert_eq!(key_from_deep_link("sayzap://activate?key="), None);
        assert_eq!(key_from_deep_link("sayzap://activate?key=%20"), None);
        assert_eq!(key_from_deep_link("sayzap://activate"), None);
        assert_eq!(key_from_deep_link("https://example.com/activate?key=SZ1-0"), None);
    }

    #[test]
    fn deep_links_round_trip() {
        let key = seed_key();
        let text = sample().sign(&key).unwrap();
        let link = deep_link(&text);
        assert_eq!(key_from_deep_link(&link).as_deref(), Some(text.as_str()));
        assert_eq!(key_from_deep_link("sayzap://activate/?key=SZ1-AB%2DCD").as_deref(), Some("SZ1-AB-CD"));
        assert_eq!(key_from_deep_link("sayzap://settings?key=x"), None);
        assert_eq!(key_from_deep_link("https://example.com/activate?key=x"), None);
    }

    #[test]
    fn matches_the_shared_test_vector() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/license-test-vector.json");
        let Ok(text) = std::fs::read_to_string(path) else {
            panic!("missing {path}; run `cargo run -p sayzap-keygen -- vector > docs/license-test-vector.json`");
        };
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let seed = hex::decode(v["seed_hex"].as_str().unwrap()).unwrap();
        let key = SigningKey::from_bytes(&seed.try_into().unwrap());
        assert_eq!(hex::encode(key.verifying_key().to_bytes()), v["public_key_hex"].as_str().unwrap());
        let lic = License {
            major: v["license"]["major"].as_u64().unwrap() as u8,
            test: v["license"]["test"].as_bool().unwrap(),
            issued_at: v["license"]["issued_at"].as_u64().unwrap() as u32,
            license_id: u64::from_str_radix(v["license"]["license_id_hex"].as_str().unwrap(), 16).unwrap(),
            seats: v["license"]["seats"].as_u64().unwrap() as u8,
            email: v["license"]["email"].as_str().unwrap().into(),
        };
        let expected = v["key"].as_str().unwrap();
        assert_eq!(lic.sign(&key).unwrap(), expected, "Ed25519 is deterministic, so the key must match byte for byte");
        assert_eq!(verify(expected, &key.verifying_key(), 1).unwrap().email, lic.email.to_lowercase());
    }
}
