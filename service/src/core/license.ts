// Sayzap license keys (docs/license-format.md): an Ed25519-signed payload in Crockford Base32.
// This is the TypeScript twin of crates/sayzap-license; both are tested against
// docs/license-test-vector.json and must stay byte-for-byte identical.

import * as ed from '@noble/ed25519';
import { type Bytes, bytesToHex, concatBytes, fromUtf8, hexToBytes, hmacSha256, isHex, utf8 } from './bytes.ts';
import { normalizeEmail } from './email.ts';

export { normalizeEmail };

/** ASCII domain-separation prefix of the signed message. */
export const DOMAIN = 'SAYZAP-LICENSE-V1';
export const PREFIX = 'SZ1-';
export const FORMAT = 0x01;
export const PRODUCT = 0x5a; // 'Z'
export const HEADER_LEN = 18;
export const SIG_LEN = 64;
export const MAX_EMAIL = 254;
const FLAG_TEST = 0b0000_0001;
const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

export interface LicenseFields {
  /** Major version unlocked forever (1 = every 1.x release). 1..255. */
  major: number;
  /** Issued in Stripe test mode (or by a dev tool). */
  test: boolean;
  /** Unix seconds (u32), informational. */
  issuedAt: number;
  /** 64-bit license id as 16 hex characters. */
  licenseIdHex: string;
  /** Machines the EULA allows (informational). 0..255. */
  seats: number;
  /** Purchaser email; trimmed and lower-cased before encoding. */
  email: string;
}

export class LicenseError extends Error {
  readonly code: 'malformed' | 'bad_length' | 'unknown_format' | 'wrong_product' | 'bad_signature' | 'old_major' | 'invalid_field';
  constructor(code: LicenseError['code'], message: string) {
    super(message);
    this.name = 'LicenseError';
    this.code = code;
  }
}

/** `SZ-0123-4567`: the first 8 hex digits of the license id, for support conversations. */
export function shortId(licenseIdHex: string): string {
  const hex = licenseIdHex.toUpperCase();
  return `SZ-${hex.slice(0, 4)}-${hex.slice(4, 8)}`;
}

export function deepLink(key: string): string {
  return `sayzap://activate?key=${encodeURIComponent(key.trim())}`;
}

/**
 * The https page that opens the app (`/activate/` on the site). Email apps often drop links with
 * custom schemes, so emails link here; the key travels in the fragment, which browsers never send
 * to the server.
 */
export function activateUrl(siteUrl: string, key: string): string {
  return `${siteUrl.replace(/\/+$/, '')}/activate/#key=${encodeURIComponent(key.trim())}`;
}

// ---------------------------------------------------------------------------------------------
// Crockford Base32

/** Crockford Base32, upper-case, no padding; the last group is right-padded with zero bits. */
export function base32Encode(bytes: Uint8Array): string {
  let out = '';
  let acc = 0;
  let bits = 0;
  for (const b of bytes) {
    acc = (acc << 8) | b;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      out += ALPHABET[(acc >>> bits) & 31];
    }
    acc &= (1 << bits) - 1;
  }
  if (bits > 0) out += ALPHABET[(acc << (5 - bits)) & 31];
  return out;
}

/** Decodes Crockford Base32 (case-insensitive, O→0, I/L→1). Trailing pad bits are dropped. */
export function base32Decode(text: string): Bytes | null {
  const out: number[] = [];
  let acc = 0;
  let bits = 0;
  for (const ch of text) {
    const c = ch >= 'a' && ch <= 'z' ? String.fromCharCode(ch.charCodeAt(0) - 32) : ch;
    let v: number;
    if (c === 'O') v = 0;
    else if (c === 'I' || c === 'L') v = 1;
    else {
      v = ALPHABET.indexOf(c);
      if (v < 0 || c.length !== 1) return null;
    }
    acc = (acc << 5) | v;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      out.push((acc >>> bits) & 0xff);
    }
    acc &= (1 << bits) - 1;
  }
  return Uint8Array.from(out);
}

/**
 * Forgiving key parser (same rules as the app): ignores whitespace and `-`, accepts lower case,
 * an optional `SZ1` prefix (also `SZL`/`SZI`, a Crockford misreading of the 1) and `%2D`.
 */
export function decodeKeyText(text: string): Bytes | null {
  let s = text.replace(/\s/gu, '');
  if (s.includes('%')) s = s.replaceAll('%2D', '-').replaceAll('%2d', '-');
  const upper = s.replace(/[a-z]/g, (c) => c.toUpperCase());
  let body = upper;
  for (const prefix of ['SZ1', 'SZL', 'SZI']) {
    if (upper.startsWith(prefix)) {
      body = upper.slice(prefix.length).replace(/^-+/, '');
      break;
    }
  }
  const cleaned = body.replaceAll('-', '');
  if (cleaned.length === 0) return null;
  return base32Decode(cleaned);
}

// ---------------------------------------------------------------------------------------------
// Payload, signing, verification

function checkByte(name: string, value: number, min: number, max: number): number {
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new LicenseError('invalid_field', `${name} must be an integer in ${min}..${max}`);
  }
  return value;
}

/** The unsigned payload bytes (everything before the signature). */
export function encodePayload(fields: LicenseFields): Bytes {
  const email = utf8(normalizeEmail(fields.email));
  if (email.length > MAX_EMAIL) throw new LicenseError('invalid_field', 'email is too long');
  if (!isHex(fields.licenseIdHex, 16)) throw new LicenseError('invalid_field', 'licenseIdHex must be 16 hex characters');
  const out = new Uint8Array(HEADER_LEN + email.length);
  const view = new DataView(out.buffer);
  out[0] = FORMAT;
  out[1] = PRODUCT;
  out[2] = checkByte('major', fields.major, 1, 255);
  out[3] = fields.test ? FLAG_TEST : 0;
  view.setUint32(4, checkByte('issuedAt', fields.issuedAt, 0, 0xffff_ffff));
  out.set(hexToBytes(fields.licenseIdHex), 8);
  out[16] = checkByte('seats', fields.seats, 0, 255);
  out[17] = email.length;
  out.set(email, HEADER_LEN);
  return out;
}

function signedMessage(payload: Uint8Array): Bytes {
  return concatBytes(utf8(DOMAIN), payload);
}

function seedBytes(seed: Uint8Array | string): Bytes {
  const bytes = typeof seed === 'string' ? hexToBytes(seed.trim()) : new Uint8Array(seed);
  if (bytes.length !== 32) throw new LicenseError('invalid_field', 'signing key must be a 32-byte Ed25519 seed');
  return bytes;
}

/** Signs and encodes a license as `SZ1-…`. Ed25519 is deterministic: same input, same key. */
export async function signLicense(fields: LicenseFields, seed: Uint8Array | string): Promise<string> {
  const payload = encodePayload(fields);
  const signature = await ed.signAsync(signedMessage(payload), seedBytes(seed));
  return PREFIX + base32Encode(concatBytes(payload, signature));
}

export async function publicKeyFromSeed(seed: Uint8Array | string): Promise<Bytes> {
  return new Uint8Array(await ed.getPublicKeyAsync(seedBytes(seed)));
}

export interface DecodedLicense extends LicenseFields {
  shortId: string;
}

/** Decodes and verifies a key (forgiving parser), checking that it unlocks `appMajor`. */
export async function verifyLicenseKey(
  text: string,
  publicKey: Uint8Array | string,
  appMajor = 1,
): Promise<DecodedLicense> {
  const bytes = decodeKeyText(text);
  if (!bytes) throw new LicenseError('malformed', "That doesn't look like a Sayzap license key.");
  if (bytes.length < HEADER_LEN + SIG_LEN) throw new LicenseError('bad_length', 'license key is damaged or incomplete');
  const emailLen = bytes[17]!;
  if (bytes.length !== HEADER_LEN + emailLen + SIG_LEN) {
    throw new LicenseError('bad_length', 'license key is damaged or incomplete');
  }
  if (bytes[0] !== FORMAT) throw new LicenseError('unknown_format', 'license key uses an unknown format');
  if (bytes[1] !== PRODUCT) throw new LicenseError('wrong_product', 'license key is for a different product');
  if ((bytes[3]! & ~FLAG_TEST) !== 0) throw new LicenseError('unknown_format', 'license key has unknown flags');
  const payload = bytes.subarray(0, HEADER_LEN + emailLen);
  const signature = bytes.subarray(HEADER_LEN + emailLen);
  const pub = typeof publicKey === 'string' ? hexToBytes(publicKey.trim()) : publicKey;
  let ok = false;
  try {
    ok = await ed.verifyAsync(signature, signedMessage(payload), pub);
  } catch {
    ok = false;
  }
  if (!ok) throw new LicenseError('bad_signature', "license key isn't valid");
  const view = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
  const licenseIdHex = bytesToHex(payload.subarray(8, 16));
  const decoded: DecodedLicense = {
    major: payload[2]!,
    test: (payload[3]! & FLAG_TEST) !== 0,
    issuedAt: view.getUint32(4),
    licenseIdHex,
    seats: payload[16]!,
    email: fromUtf8(payload.subarray(HEADER_LEN)),
    shortId: shortId(licenseIdHex),
  };
  if (decoded.major < appMajor) throw new LicenseError('old_major', `key is for ${decoded.major}.x, app is ${appMajor}.x`);
  return decoded;
}

/**
 * The 64-bit license id for a PaymentIntent: HMAC-SHA256(seed, "SAYZAP-LICENSE-ID-V1\0" ‖ pi id),
 * truncated to 8 bytes. Pseudorandom to anyone without the signing key, and deterministic, so two
 * concurrent fulfilments of the same PaymentIntent (webhook retry racing the success-page poll on
 * an eventually consistent store) produce the very same key — one key per PaymentIntent, ever.
 */
export async function deriveLicenseId(seed: Uint8Array | string, paymentIntentId: string): Promise<string> {
  const mac = await hmacSha256(seedBytes(seed), concatBytes(utf8('SAYZAP-LICENSE-ID-V1'), new Uint8Array([0]), utf8(paymentIntentId)));
  return bytesToHex(mac.subarray(0, 8));
}
