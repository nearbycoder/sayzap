# Security Policy

## Supported versions

Security fixes are released for the latest `1.x` version of Sayzap.

| Version | Supported |
| --- | --- |
| `1.0.x` (latest) | Yes |
| `< 1.0.0` (betas) | No — please upgrade to the latest release |

## Reporting a vulnerability

**Please do not report security vulnerabilities in public GitHub issues.**

Instead, report them privately using GitHub's built-in **Private Vulnerability Reporting**:

1. Open the [Sayzap Security Advisories page](https://github.com/nearbycoder/sayzap/security/advisories).
2. Click **Report a vulnerability**.
3. Describe the issue, affected platform/version, reproduction steps, and any proof-of-concept details.

### What to expect

- **Acknowledgement:** within 3 business days.
- **Triage & fix plan:** we will confirm severity and coordinate a fix before public disclosure.
- **Credit:** with your permission, we will credit you in the security advisory and `CHANGELOG.md`.

## Security model overview

- **On-device processing:** microphone audio and transcripts stay in memory or local user storage (`history.jsonl`, optional). Nothing is uploaded to external servers.
- **Model integrity:** every Whisper, Qwen3.5, and Silero VAD download URL in `crates/sayzap-core/src/models.rs` is pinned to an immutable Hugging Face commit hash and verified against a hardcoded SHA-256 digest before use.
- **Signed update manifests:** in-app update checks verify an Ed25519 signature (`SAYZAP-UPDATE-V1`) on `update-manifest.json` against the compiled-in public key, and verify downloaded installers against the signed manifest's SHA-256 checksum.
- **Clipboard hygiene:** when pasting into apps that reject typed input, Sayzap marks clipboard entries as transient (`org.nspasteboard.TransientType` on macOS, clipboard-history exclusion formats on Windows) and restores the previous clipboard if unchanged.
- **Sensitive fields:** Sayzap refuses to inject keystrokes into macOS Secure Input fields (password prompts) and elevated Windows Administrator windows when running as a standard user.
