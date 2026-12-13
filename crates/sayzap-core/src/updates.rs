//! In-app update check against GitHub Releases, trusting only a signed manifest.
//!
//! Each release carries `update-manifest.json` and `update-manifest.json.sig` (base64 Ed25519
//! over `"SAYZAP-UPDATE-V1" ‖ manifest bytes`, made by `sayzap-keygen sign-manifest`). The app
//! verifies the signature with an embedded public key before believing anything in it, then
//! verifies the installer's SHA-256 after downloading. Users can switch the check off.

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

pub const DOMAIN: &[u8] = b"SAYZAP-UPDATE-V1";
pub const UPDATE_PUBLIC_KEY: &str = "186d31c5f8a73998c6380d3733e2f01e24e214facd248856a37d6e334d94d77c";

pub fn public_key_from_hex(hex_str: &str) -> Result<VerifyingKey, String> {
    let bytes = hex::decode(hex_str.trim()).map_err(|e| format!("bad hex public key: {e}"))?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| "public key must be 32 bytes".to_string())?;
    VerifyingKey::from_bytes(&arr).map_err(|e| format!("invalid Ed25519 public key: {e}"))
}

pub fn embedded_public_key() -> VerifyingKey {
    let hex_key = match option_env!("SAYZAP_UPDATE_PUBLIC_KEY") {
        Some(k) if k.len() == 64 => k,
        _ => UPDATE_PUBLIC_KEY,
    };
    public_key_from_hex(hex_key).expect("embedded update public key is valid")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    /// "macos", "windows", "linux"
    pub os: String,
    /// "universal", "x86_64", "aarch64"
    pub arch: String,
    /// "dmg", "nsis", "zip", "appimage", "deb"
    pub kind: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

fn default_major() -> u8 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub date: String,
    /// Schema major version (kept in manifest JSON for compatibility with earlier beta builds).
    #[serde(default = "default_major")]
    pub major: u8,
    pub notes: String,
    pub release_url: String,
    pub assets: Vec<Asset>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum UpdateError {
    #[error("The update information isn't signed by Sayzap.")]
    BadSignature,
    #[error("The update information is malformed: {0}")]
    Malformed(String),
    #[error("Couldn't check for updates: {0}")]
    Network(String),
}

pub fn verify(manifest: &[u8], signature_b64: &str, key: &VerifyingKey) -> Result<Manifest, UpdateError> {
    let sig_bytes = base64::engine::general_purpose::STANDARD.decode(signature_b64.trim()).map_err(|_| UpdateError::BadSignature)?;
    let sig = Signature::from_slice(&sig_bytes).map_err(|_| UpdateError::BadSignature)?;
    let mut msg = Vec::with_capacity(DOMAIN.len() + manifest.len());
    msg.extend_from_slice(DOMAIN);
    msg.extend_from_slice(manifest);
    key.verify_strict(&msg, &sig).map_err(|_| UpdateError::BadSignature)?;
    serde_json::from_slice(manifest).map_err(|e| UpdateError::Malformed(e.to_string()))
}

/// Whether `candidate` is newer than `current` (semver; pre-releases order below their release).
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (semver::Version::parse(current.trim_start_matches('v')), semver::Version::parse(candidate.trim_start_matches('v'))) {
        (Ok(a), Ok(b)) => b > a,
        _ => false,
    }
}

impl Manifest {
    /// The installer for this machine and CPU architecture (prefers exact `arch`, falls back to
    /// `"universal"`, and rejects mismatched architectures).
    pub fn asset_for_arch(&self, os: &str, arch: &str, preferred_kinds: &[&str]) -> Option<&Asset> {
        preferred_kinds.iter().find_map(|k| {
            self.assets
                .iter()
                .find(|a| a.os == os && a.kind == *k && a.arch == arch)
                .or_else(|| self.assets.iter().find(|a| a.os == os && a.kind == *k && a.arch == "universal"))
        })
    }

    /// The installer for `os` matching the current host architecture (or `"universal"`).
    pub fn asset_for(&self, os: &str, preferred_kinds: &[&str]) -> Option<&Asset> {
        self.asset_for_arch(os, current_arch(), preferred_kinds)
    }
}

pub fn current_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

pub fn current_arch() -> &'static str {
    std::env::consts::ARCH
}

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    UpToDate { latest: String },
    Available(Manifest),
}

#[cfg(feature = "net")]
#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[cfg(feature = "net")]
#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[cfg(feature = "net")]
/// Asks GitHub for recent releases, picks the newest one that has a signed manifest, verifies it
/// and compares versions. Blocking; run off the UI thread.
pub fn check(repo: &str, current: &str, include_prereleases: bool, key: &VerifyingKey) -> Result<Check, UpdateError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(concat!("Sayzap/", env!("CARGO_PKG_VERSION"), " (update check)"))
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=10");
    let body = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| UpdateError::Network(e.to_string()))?
        .into_body()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let releases: Vec<GhRelease> = serde_json::from_str(&body).map_err(|e| UpdateError::Malformed(e.to_string()))?;
    let mut best: Option<(semver::Version, String, String)> = None;
    for r in releases {
        if r.draft || (!include_prereleases && r.prerelease) {
            continue;
        }
        let Ok(v) = semver::Version::parse(r.tag_name.trim_start_matches('v')) else { continue };
        if !include_prereleases && !v.pre.is_empty() {
            continue;
        }
        let find = |name: &str| {
            r.assets
                .iter()
                .find(|a| a.name == name && a.browser_download_url.starts_with("https://"))
                .map(|a| a.browser_download_url.clone())
        };
        if let (Some(m), Some(s)) = (find("update-manifest.json"), find("update-manifest.json.sig"))
            && best.as_ref().is_none_or(|(bv, _, _)| v > *bv)
        {
            best = Some((v, m, s));
        }
    }
    let Some((best_ver, manifest_url, sig_url)) = best else {
        return Ok(Check::UpToDate { latest: current.into() });
    };
    if semver::Version::parse(current.trim_start_matches('v')).is_ok_and(|cur| best_ver <= cur) {
        return Ok(Check::UpToDate { latest: best_ver.to_string() });
    }
    let fetch = |u: &str, max_bytes: u64| -> Result<Vec<u8>, UpdateError> {
        if !u.starts_with("https://") {
            return Err(UpdateError::Malformed("non-HTTPS update URL".into()));
        }
        agent
            .get(u)
            .call()
            .map_err(|e| UpdateError::Network(e.to_string()))?
            .into_body()
            .with_config()
            .limit(max_bytes)
            .read_to_vec()
            .map_err(|e| UpdateError::Network(e.to_string()))
    };
    let manifest_bytes = fetch(&manifest_url, 1024 * 1024)?;
    let sig_bytes = fetch(&sig_url, 4096)?;
    let sig = String::from_utf8_lossy(&sig_bytes);
    let manifest = verify(&manifest_bytes, &sig, key)?;
    if !include_prereleases
        && semver::Version::parse(manifest.version.trim_start_matches('v')).is_ok_and(|v| !v.pre.is_empty())
    {
        return Ok(Check::UpToDate { latest: current.into() });
    }
    if manifest.assets.iter().any(|a| !a.url.starts_with("https://")) {
        return Err(UpdateError::Malformed("update asset URL must use HTTPS".into()));
    }
    Ok(classify(current, manifest))
}

pub fn classify(current: &str, manifest: Manifest) -> Check {
    if !is_newer(current, &manifest.version) {
        return Check::UpToDate { latest: manifest.version };
    }
    Check::Available(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sample() -> Manifest {
        Manifest {
            version: "1.0.1".into(),
            date: "2026-12-10".into(),
            major: 1,
            notes: "Fixes".into(),
            release_url: "https://github.com/x/y/releases/tag/v1.0.1".into(),
            assets: vec![
                Asset { os: "macos".into(), arch: "universal".into(), kind: "dmg".into(), url: "u".into(), sha256: "0".repeat(64), size: 1 },
                Asset { os: "linux".into(), arch: "x86_64".into(), kind: "appimage".into(), url: "a".into(), sha256: "1".repeat(64), size: 1 },
                Asset { os: "linux".into(), arch: "x86_64".into(), kind: "deb".into(), url: "d".into(), sha256: "2".repeat(64), size: 1 },
            ],
        }
    }

    fn sign(sk: &SigningKey, bytes: &[u8]) -> String {
        let mut msg = DOMAIN.to_vec();
        msg.extend_from_slice(bytes);
        base64::engine::general_purpose::STANDARD.encode(sk.sign(&msg).to_bytes())
    }

    #[test]
    fn verifies_signed_manifests_only() {
        let sk = SigningKey::from_bytes(&[3u8; 32]);
        let bytes = serde_json::to_vec(&sample()).unwrap();
        let sig = sign(&sk, &bytes);
        assert_eq!(verify(&bytes, &sig, &sk.verifying_key()).unwrap(), sample());
        let mut tampered = bytes.clone();
        tampered[10] ^= 1;
        assert_eq!(verify(&tampered, &sig, &sk.verifying_key()), Err(UpdateError::BadSignature));
        let other = SigningKey::from_bytes(&[4u8; 32]);
        assert_eq!(verify(&bytes, &sig, &other.verifying_key()), Err(UpdateError::BadSignature));
        assert_eq!(verify(&bytes, "!!", &sk.verifying_key()), Err(UpdateError::BadSignature));
    }

    #[test]
    fn version_ordering_and_classification() {
        assert!(is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("1.0.0-beta.1", "1.0.0-beta.2"));
        assert!(is_newer("1.0.0-beta.1", "1.0.0"));
        assert!(!is_newer("1.0.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "garbage"));
        assert!(matches!(classify("1.0.0", sample()), Check::Available(_)));
        let mut two = sample();
        two.version = "2.0.0".into();
        two.major = 2;
        assert!(matches!(classify("1.0.0", two), Check::Available(_)));
        assert!(matches!(classify("1.0.1", sample()), Check::UpToDate { .. }));
    }

    #[test]
    fn picks_the_installer_kind_and_arch() {
        let m = sample();
        assert_eq!(m.asset_for_arch("linux", "x86_64", &["appimage", "deb"]).unwrap().kind, "appimage");
        assert_eq!(m.asset_for_arch("linux", "x86_64", &["deb", "appimage"]).unwrap().kind, "deb");
        assert!(m.asset_for_arch("linux", "aarch64", &["appimage", "deb"]).is_none());
        assert_eq!(m.asset_for_arch("macos", "aarch64", &["dmg"]).unwrap().arch, "universal");
        assert_eq!(m.asset_for_arch("macos", "x86_64", &["dmg"]).unwrap().arch, "universal");
        assert!(m.asset_for_arch("windows", "x86_64", &["nsis"]).is_none());
        let _ = embedded_public_key();
    }

    #[test]
    #[cfg(feature = "net")]
    #[ignore = "network: reads the published releases on GitHub"]
    fn published_release_has_a_valid_signed_manifest() {
        let key = embedded_public_key();
        match check(crate::RELEASES_REPO, "1.0.0-beta.1", false, &key) {
            Ok(Check::Available(m)) => {
                assert!(semver::Version::parse(&m.version).unwrap() >= semver::Version::parse("1.0.0").unwrap());
                assert!(m.assets.iter().any(|a| a.os == "macos") && m.assets.iter().any(|a| a.os == "windows") && m.assets.iter().any(|a| a.os == "linux"));
                assert!(m.assets.iter().all(|a| a.sha256.len() == 64 && a.size > 0));
            }
            other => panic!("expected an update offer, got {other:?}"),
        }
    }
}
