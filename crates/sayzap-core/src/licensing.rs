//! Trial, free allowance and license state.
//!
//! - First launch starts a 14-day trial with everything included.
//! - After the trial, 5 minutes of dictation per day stay free, forever (reset at local midnight).
//! - A license key (verified offline with the embedded public key) removes the limit for every
//!   release of this major version. Deactivating removes it from this machine so it can move.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate, Utc};
use ed25519_dalek::VerifyingKey;
use sayzap_license::{License, LicenseError};
use serde::{Deserialize, Serialize};

pub const TRIAL_DAYS: i64 = 14;
pub const FREE_SECONDS_PER_DAY: u64 = 5 * 60;

/// The throwaway development/test public key. Release builds for sale set
/// `SAYZAP_LICENSE_PUBLIC_KEY` at build time to the production key (see PAYMENTS.md).
pub const DEV_LICENSE_PUBLIC_KEY: &str = "c4b7ed084ddc41700a636f069c86c5d5499ae495c38b7d7eb4945881aff808e6";

pub fn embedded_public_key_hex() -> &'static str {
    match option_env!("SAYZAP_LICENSE_PUBLIC_KEY") {
        Some(k) if k.len() == 64 => k,
        _ => DEV_LICENSE_PUBLIC_KEY,
    }
}

/// True when this build only accepts development/test keys.
pub fn is_test_build() -> bool {
    embedded_public_key_hex() == DEV_LICENSE_PUBLIC_KEY
}

pub fn embedded_public_key() -> VerifyingKey {
    sayzap_license::public_key_from_hex(embedded_public_key_hex()).expect("embedded license public key is valid")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    pub first_run: Option<DateTime<Utc>>,
    pub day: Option<NaiveDate>,
    pub seconds_today: u64,
    pub total_seconds: u64,
    pub dictations: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct StoredLicense {
    key: String,
    activated_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entitlement {
    Licensed(License),
    Trial { days_left: i64, ends: DateTime<Utc> },
    Free { seconds_left_today: u64 },
}

impl Entitlement {
    pub fn is_unlimited(&self) -> bool {
        !matches!(self, Entitlement::Free { .. })
    }
}

/// Whether a dictation may start, and for how long.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Allowance {
    Unlimited,
    Seconds(u64),
    UsedUp,
}

pub struct Licensing {
    public_key: VerifyingKey,
    license_path: PathBuf,
    usage_path: PathBuf,
    license: Option<License>,
    key: Option<String>,
    pub usage: Usage,
    /// True in test builds (dev public key); release builds refuse test-mode keys.
    pub accept_test_keys: bool,
}

impl Licensing {
    pub fn load(license_path: &Path, usage_path: &Path, public_key: VerifyingKey, now: DateTime<Utc>) -> Self {
        let mut usage: Usage = std::fs::read(usage_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if usage.first_run.is_none() {
            usage.first_run = Some(now);
        }
        let accept_test_keys = is_test_build() || public_key.to_bytes() != embedded_public_key().to_bytes();
        let mut me = Self { public_key, license_path: license_path.into(), usage_path: usage_path.into(), license: None, key: None, usage, accept_test_keys };
        if let Some(stored) = std::fs::read(license_path).ok().and_then(|b| serde_json::from_slice::<StoredLicense>(&b).ok()) {
            match me.verify(&stored.key) {
                Ok(lic) => {
                    me.license = Some(lic);
                    me.key = Some(stored.key);
                }
                Err(e) => log::warn!("stored license rejected: {e}"),
            }
        }
        let _ = me.save_usage();
        me
    }

    /// Signature, product and major checks, plus: release builds (with the production public key)
    /// never accept keys flagged as issued in Stripe test mode.
    fn verify(&self, key_text: &str) -> Result<License, LicenseError> {
        let lic = sayzap_license::verify(key_text, &self.public_key, crate::APP_MAJOR)?;
        if lic.test && !self.accept_test_keys {
            return Err(LicenseError::TestKey);
        }
        Ok(lic)
    }

    pub fn license(&self) -> Option<&License> {
        self.license.as_ref()
    }

    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub fn entitlement(&self, now: DateTime<Utc>) -> Entitlement {
        if let Some(l) = &self.license {
            return Entitlement::Licensed(l.clone());
        }
        let start = self.usage.first_run.unwrap_or(now);
        let ends = start + chrono::Duration::days(TRIAL_DAYS);
        if now < ends {
            // Count partial days as a whole day left ("1 day left" on the last day).
            let secs = (ends - now).num_seconds();
            let days_left = (secs + 86_399) / 86_400;
            return Entitlement::Trial { days_left, ends };
        }
        Entitlement::Free { seconds_left_today: FREE_SECONDS_PER_DAY.saturating_sub(self.seconds_today(now)) }
    }

    pub fn allowance(&self, now: DateTime<Utc>) -> Allowance {
        match self.entitlement(now) {
            Entitlement::Licensed(_) | Entitlement::Trial { .. } => Allowance::Unlimited,
            Entitlement::Free { seconds_left_today: 0 } => Allowance::UsedUp,
            Entitlement::Free { seconds_left_today } => Allowance::Seconds(seconds_left_today),
        }
    }

    fn seconds_today(&self, now: DateTime<Utc>) -> u64 {
        if self.usage.day == Some(now.with_timezone(&Local).date_naive()) { self.usage.seconds_today } else { 0 }
    }

    /// Records one dictation's audio length.
    pub fn record(&mut self, audio_ms: u64, now: DateTime<Utc>) {
        let today = now.with_timezone(&Local).date_naive();
        if self.usage.day != Some(today) {
            self.usage.day = Some(today);
            self.usage.seconds_today = 0;
        }
        let secs = audio_ms.div_ceil(1000);
        self.usage.seconds_today += secs;
        self.usage.total_seconds += secs;
        self.usage.dictations += 1;
        let _ = self.save_usage();
    }

    /// Verifies and stores a key. On success the app is unlocked immediately.
    pub fn activate(&mut self, key_text: &str, now: DateTime<Utc>) -> Result<License, LicenseError> {
        let lic = self.verify(key_text)?;
        let canonical = key_text.split_whitespace().collect::<String>();
        let stored = StoredLicense { key: canonical.clone(), activated_at: Some(now) };
        if let Ok(json) = serde_json::to_vec_pretty(&stored) {
            if let Err(e) = crate::write_atomic(&self.license_path, &json) {
                log::error!("couldn't save the license: {e}");
            }
        }
        self.license = Some(lic.clone());
        self.key = Some(canonical);
        Ok(lic)
    }

    /// Removes the license from this machine and returns its key so it can be moved elsewhere.
    pub fn deactivate(&mut self) -> Option<String> {
        let key = self.key.take();
        self.license = None;
        let _ = std::fs::remove_file(&self.license_path);
        key
    }

    fn save_usage(&self) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(&self.usage).map_err(std::io::Error::other)?;
        crate::write_atomic(&self.usage_path, &json)
    }
}

/// Formats seconds as "4:59".
pub fn mmss(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn setup() -> (tempfile::TempDir, SigningKey) {
        (tempfile::tempdir().unwrap(), SigningKey::from_bytes(&[9u8; 32]))
    }

    fn key_for(sk: &SigningKey, major: u8) -> String {
        License { major, test: true, issued_at: 1, license_id: 42, seats: 3, email: "a@b.co".into() }.sign(sk).unwrap()
    }

    #[test]
    fn trial_then_daily_allowance() {
        let (dir, sk) = setup();
        let lp = dir.path().join("license.json");
        let up = dir.path().join("usage.json");
        let start = ts("2026-12-01T10:00:00Z");
        let mut l = Licensing::load(&lp, &up, sk.verifying_key(), start);
        assert_eq!(l.entitlement(start), Entitlement::Trial { days_left: 14, ends: ts("2026-12-15T10:00:00Z") });
        assert_eq!(l.allowance(start), Allowance::Unlimited);
        // The trial start survives restarts.
        let l2 = Licensing::load(&lp, &up, sk.verifying_key(), ts("2026-12-10T10:00:00Z"));
        assert!(matches!(l2.entitlement(ts("2026-12-10T10:00:00Z")), Entitlement::Trial { days_left: 5, .. }));
        let after = ts("2026-12-20T12:00:00Z");
        assert_eq!(l.allowance(after), Allowance::Seconds(300));
        l.record(120_400, after);
        assert_eq!(l.allowance(after), Allowance::Seconds(179));
        l.record(200_000, after);
        assert_eq!(l.allowance(after), Allowance::UsedUp);
        // A new local day resets it.
        assert_eq!(l.allowance(ts("2026-12-22T12:00:00Z")), Allowance::Seconds(300));
    }

    #[test]
    fn activation_persists_and_deactivation_returns_the_key() {
        let (dir, sk) = setup();
        let lp = dir.path().join("license.json");
        let up = dir.path().join("usage.json");
        let now = ts("2027-02-01T10:00:00Z");
        let mut l = Licensing::load(&lp, &up, sk.verifying_key(), ts("2026-01-01T00:00:00Z"));
        assert!(matches!(l.entitlement(now), Entitlement::Free { .. }));
        let key = key_for(&sk, 1);
        let lic = l.activate(&format!("  {key}\n"), now).unwrap();
        assert_eq!(lic.email, "a@b.co");
        assert!(l.entitlement(now).is_unlimited());
        let reloaded = Licensing::load(&lp, &up, sk.verifying_key(), now);
        assert!(matches!(reloaded.entitlement(now), Entitlement::Licensed(_)));
        let mut reloaded = reloaded;
        assert_eq!(reloaded.deactivate().as_deref(), Some(key.as_str()));
        assert!(!lp.exists());
        assert!(matches!(Licensing::load(&lp, &up, sk.verifying_key(), now).entitlement(now), Entitlement::Free { .. }));
    }

    #[test]
    fn bad_keys_are_refused_with_reasons() {
        let (dir, sk) = setup();
        let mut l = Licensing::load(&dir.path().join("l.json"), &dir.path().join("u.json"), sk.verifying_key(), Utc::now());
        assert_eq!(l.activate("nope", Utc::now()).unwrap_err(), LicenseError::BadLength);
        let other = SigningKey::from_bytes(&[1u8; 32]);
        assert_eq!(l.activate(&key_for(&other, 1), Utc::now()).unwrap_err(), LicenseError::BadSignature);
        assert!(l.license().is_none());
    }

    #[test]
    fn release_builds_refuse_test_keys() {
        let (dir, sk) = setup();
        let mut l = Licensing::load(&dir.path().join("l.json"), &dir.path().join("u.json"), sk.verifying_key(), Utc::now());
        l.accept_test_keys = false;
        assert_eq!(l.activate(&key_for(&sk, 1), Utc::now()).unwrap_err(), LicenseError::TestKey);
        let live = License { major: 1, test: false, issued_at: 1, license_id: 7, seats: 3, email: "a@b.co".into() }.sign(&sk).unwrap();
        assert!(l.activate(&live, Utc::now()).is_ok());
    }

    #[test]
    fn embedded_key_parses() {
        let _ = embedded_public_key();
        assert_eq!(mmss(299), "4:59");
    }
}
