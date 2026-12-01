# Sayzap license key format (v1)

A Sayzap license key is a self-contained, offline-verifiable token. The app checks it
with an Ed25519 public key compiled into the binary, so activation never needs a server.

## Layout

All integers are big-endian.

| Offset | Size | Field | Notes |
| --- | --- | --- | --- |
| 0 | 1 | `format` | `0x01` |
| 1 | 1 | `product` | `0x5A` (`'Z'`, Sayzap) |
| 2 | 1 | `major` | Major version this key unlocks forever (`1` = every 1.x release) |
| 3 | 1 | `flags` | bit 0: test key (issued in Stripe test mode or by the dev tool); bits 1–7 must be 0 |
| 4 | 4 | `issued_at` | Unix seconds (u32) |
| 8 | 8 | `license_id` | 64 random bits; the server's primary key for the purchase |
| 16 | 1 | `seats` | Personal-use machines allowed by the EULA (informational, `3`) |
| 17 | 1 | `email_len` | `N`, 0–254 |
| 18 | N | `email` | Purchaser email, UTF-8, trimmed and lower-cased |
| 18+N | 64 | `signature` | Ed25519 over `"SAYZAP-LICENSE-V1" ‖ bytes[0 .. 18+N]` |

The signed message is the ASCII domain-separation string `SAYZAP-LICENSE-V1` (17 bytes,
no terminator) followed by the payload bytes (everything before the signature).

## Text encoding

`SZ1-` followed by the whole byte string (payload ‖ signature) in **Crockford Base32**,
upper-case, no padding:

- Alphabet: `0123456789ABCDEFGHJKMNPQRSTVWXYZ`
- Bits are taken most-significant first, 5 at a time; the final group is right-padded
  with zero bits.

Parsers must be forgiving: ignore ASCII whitespace and `-`, accept lower case, map
`O`/`o` → `0` and `I`/`i`/`L`/`l` → `1` (Crockford), and accept the key with or without
the `SZ1` prefix (the first `-` after `SZ1` is a separator and is ignored too).
Note the parser must strip the `SZ1` prefix *before* decoding: `S` and `Z` are valid
base32 symbols.

A typical key is ~165 characters. Users paste it or click a deep link; nobody types it.

## Deep link

```
sayzap://activate?key=<URL-encoded key>
```

The key alphabet is URL-safe, so encoding is a no-op in practice, but both sides
percent-decode/encode anyway.

## Verification (app)

1. Strip prefix, decode Base32, require `len >= 18 + 64` and `len == 18 + email_len + 64`.
2. Require `format == 1`, `product == 0x5A`, `flags & 0xFE == 0`.
3. Verify the Ed25519 signature with the embedded public key (strict verification).
4. Require `major >= app major version` (a 1.x key unlocks 1.x; a 2.x app asks for an upgrade).
5. `issued_at` is informational (never compared with the clock, so clock changes can't break it).

## Keys

- **Production keypair**: generated once by the owner (see `PAYMENTS.md`), private half stored
  only as a secret on the serverless host (`LICENSE_SIGNING_KEY`), public half baked into release
  builds via the `SAYZAP_LICENSE_PUBLIC_KEY` build-time environment variable (64 hex chars).
- **Development/test keypair**: a throwaway keypair. Its public key is the default compiled into
  builds when `SAYZAP_LICENSE_PUBLIC_KEY` is unset (so pre-release builds accept test keys only).
  Its private key is never committed; it lives in the git-ignored `.dev-secrets/` directory on the
  developer machine. Unit tests generate their own ephemeral keypairs.

Private keys are 32-byte Ed25519 seeds, hex-encoded (64 hex chars).

## Test vector

`tools/keygen` (`cargo run -p sayzap-keygen -- vector`) prints a deterministic vector from the
seed `000102…1f` (bytes 0..32). Both the Rust implementation and the TypeScript service test
against the same vector, checked into `docs/license-test-vector.json`.
