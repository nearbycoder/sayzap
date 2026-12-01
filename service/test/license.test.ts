import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { bytesToHex, hexToBytes } from '../src/core/bytes.ts';
import {
  base32Decode,
  base32Encode,
  decodeKeyText,
  activateUrl,
  deepLink,
  deriveLicenseId,
  encodePayload,
  HEADER_LEN,
  LicenseError,
  type LicenseFields,
  PREFIX,
  publicKeyFromSeed,
  shortId,
  SIG_LEN,
  signLicense,
  verifyLicenseKey,
} from '../src/core/license.ts';

const vectorPath = fileURLToPath(new URL('../../docs/license-test-vector.json', import.meta.url));
const vector = JSON.parse(readFileSync(vectorPath, 'utf8')) as {
  seed_hex: string;
  public_key_hex: string;
  key: string;
  deep_link: string;
  license: { major: number; test: boolean; issued_at: number; license_id_hex: string; seats: number; email: string };
};

const vectorFields: LicenseFields = {
  major: vector.license.major,
  test: vector.license.test,
  issuedAt: vector.license.issued_at,
  licenseIdHex: vector.license.license_id_hex,
  seats: vector.license.seats,
  email: vector.license.email,
};

describe('shared test vector (docs/license-test-vector.json)', () => {
  it('derives the vector public key from the seed', async () => {
    expect(bytesToHex(await publicKeyFromSeed(vector.seed_hex))).toBe(vector.public_key_hex);
  });

  it('signs the vector license to exactly the same key, byte for byte', async () => {
    const key = await signLicense(vectorFields, vector.seed_hex);
    expect(key).toBe(vector.key);
    expect(decodeKeyText(key)).toEqual(decodeKeyText(vector.key));
  });

  it('builds the same deep link', () => {
    expect(deepLink(vector.key)).toBe(vector.deep_link);
  });

  it('verifies the vector key and decodes every field', async () => {
    const decoded = await verifyLicenseKey(vector.key, vector.public_key_hex, 1);
    expect(decoded).toEqual({ ...vectorFields, shortId: 'SZ-0123-4567' });
  });

  it('lays the payload out as documented', () => {
    const payload = encodePayload(vectorFields);
    expect(payload.length).toBe(HEADER_LEN + vector.license.email.length);
    expect([...payload.subarray(0, 4)]).toEqual([0x01, 0x5a, 1, 0b1]);
    expect(new DataView(payload.buffer).getUint32(4)).toBe(1_764_547_200);
    expect(bytesToHex(payload.subarray(8, 16))).toBe('0123456789abcdef');
    expect(payload[16]).toBe(3);
    expect(payload[17]).toBe(17);
    expect(new TextDecoder().decode(payload.subarray(18))).toBe('buyer@example.com');
  });
});

describe('Crockford Base32', () => {
  it('matches the Rust implementation on known values', () => {
    expect(base32Encode(new Uint8Array())).toBe('');
    expect(base32Encode(new Uint8Array([0xff]))).toBe('ZW');
    expect(base32Encode(new TextEncoder().encode('hello'))).toBe('D1JPRV3F');
    expect(new TextDecoder().decode(base32Decode('D1JPRV3F')!)).toBe('hello');
    expect(new TextDecoder().decode(base32Decode('d1jprv3f')!)).toBe('hello');
  });

  it('round-trips every length from 0 to 39 bytes', () => {
    for (let len = 0; len < 40; len++) {
      const data = Uint8Array.from({ length: len }, (_, i) => (i * 37 + 11) & 0xff);
      expect(base32Decode(base32Encode(data))).toEqual(data);
    }
  });

  it('uses only the Crockford alphabet', () => {
    const encoded = base32Encode(Uint8Array.from({ length: 256 }, (_, i) => i));
    expect(encoded).toMatch(/^[0-9A-HJKMNP-TV-Z]+$/);
  });

  it('maps O to 0 and I/L to 1, and rejects symbols outside the alphabet', () => {
    expect(base32Decode('OIL')).toEqual(base32Decode('011'));
    expect(base32Decode('U')).toBeNull();
    expect(base32Decode('AB!')).toBeNull();
  });
});

describe('forgiving key parser', () => {
  it('accepts lower case, grouping, line breaks and no prefix', async () => {
    const body = vector.key.slice(PREFIX.length);
    const grouped = body
      .toLowerCase()
      .match(/.{1,6}/g)!
      .join('-\n ');
    await expect(verifyLicenseKey(grouped, vector.public_key_hex)).resolves.toMatchObject({ email: 'buyer@example.com' });
    await expect(verifyLicenseKey(`  sz1-${body}  `, vector.public_key_hex)).resolves.toBeTruthy();
    await expect(verifyLicenseKey(vector.key.replace('SZ1-', 'SZL-'), vector.public_key_hex)).resolves.toBeTruthy();
  });

  it('applies Crockford substitutions (0→O, 1→l)', async () => {
    const swapped = vector.key.replace(/0/g, 'O').replace(/1/g, 'l');
    await expect(verifyLicenseKey(swapped, vector.public_key_hex)).resolves.toBeTruthy();
  });

  it('accepts a percent-encoded dash', async () => {
    await expect(verifyLicenseKey(vector.key.replace('SZ1-', 'SZ1%2D'), vector.public_key_hex)).resolves.toBeTruthy();
  });
});

describe('verification failures', () => {
  it('rejects a tampered key', async () => {
    const chars = [...vector.key];
    const mid = Math.floor(chars.length / 2);
    chars[mid] = chars[mid] === 'A' ? 'B' : 'A';
    await expect(verifyLicenseKey(chars.join(''), vector.public_key_hex)).rejects.toBeInstanceOf(LicenseError);
  });

  it('rejects a key signed by another keypair', async () => {
    const other = bytesToHex(await publicKeyFromSeed('07'.repeat(32)));
    await expect(verifyLicenseKey(vector.key, other)).rejects.toMatchObject({ code: 'bad_signature' });
  });

  it('rejects a key for an older major version', async () => {
    await expect(verifyLicenseKey(vector.key, vector.public_key_hex, 2)).rejects.toMatchObject({ code: 'old_major' });
  });

  it('reports truncation, garbage and empty input', async () => {
    await expect(verifyLicenseKey(vector.key.slice(0, -10), vector.public_key_hex)).rejects.toMatchObject({ code: 'bad_length' });
    await expect(verifyLicenseKey('hello', vector.public_key_hex)).rejects.toMatchObject({ code: 'bad_length' });
    await expect(verifyLicenseKey('', vector.public_key_hex)).rejects.toMatchObject({ code: 'malformed' });
    await expect(verifyLicenseKey('SZ1-!!!', vector.public_key_hex)).rejects.toMatchObject({ code: 'malformed' });
  });

  it('rejects unknown flags and products before checking the signature', async () => {
    const bytes = decodeKeyText(vector.key)!;
    const flagged = Uint8Array.from(bytes);
    flagged[3] = 0b10;
    await expect(verifyLicenseKey(base32Encode(flagged), vector.public_key_hex)).rejects.toMatchObject({ code: 'unknown_format' });
    const product = Uint8Array.from(bytes);
    product[1] = 0x41;
    await expect(verifyLicenseKey(base32Encode(product), vector.public_key_hex)).rejects.toMatchObject({ code: 'wrong_product' });
  });
});

describe('signing', () => {
  it('normalizes the email (trim + lower-case) like the Rust signer', async () => {
    const key = await signLicense({ ...vectorFields, email: '  Buyer@Example.COM ' }, vector.seed_hex);
    expect(key).toBe(vector.key);
  });

  it('produces ~165-character keys whose bytes are payload ‖ 64-byte signature', async () => {
    const key = await signLicense(vectorFields, vector.seed_hex);
    expect(key.length).toBeGreaterThan(150);
    expect(key.length).toBeLessThan(180);
    expect(decodeKeyText(key)!.length).toBe(HEADER_LEN + 17 + SIG_LEN);
  });

  it('sets the test flag only for test keys', async () => {
    const live = await signLicense({ ...vectorFields, test: false }, vector.seed_hex);
    expect((await verifyLicenseKey(live, vector.public_key_hex)).test).toBe(false);
    expect(decodeKeyText(live)![3]).toBe(0);
  });

  it('refuses out-of-range fields and over-long emails', async () => {
    await expect(signLicense({ ...vectorFields, major: 0 }, vector.seed_hex)).rejects.toThrow(/major/);
    await expect(signLicense({ ...vectorFields, seats: 256 }, vector.seed_hex)).rejects.toThrow(/seats/);
    await expect(signLicense({ ...vectorFields, issuedAt: 2 ** 32 }, vector.seed_hex)).rejects.toThrow(/issuedAt/);
    await expect(signLicense({ ...vectorFields, licenseIdHex: 'xyz' }, vector.seed_hex)).rejects.toThrow(/licenseIdHex/);
    await expect(signLicense({ ...vectorFields, email: `${'a'.repeat(250)}@b.co` }, vector.seed_hex)).rejects.toThrow(/email/);
    await expect(signLicense(vectorFields, 'abcd')).rejects.toThrow();
  });

  it('accepts a 254-byte email (the format maximum)', async () => {
    const email = `${'a'.repeat(64)}@${'b'.repeat(63)}.${'c'.repeat(63)}.${'d'.repeat(57)}.com`;
    expect(email.length).toBe(254);
    const key = await signLicense({ ...vectorFields, email }, vector.seed_hex);
    expect((await verifyLicenseKey(key, vector.public_key_hex)).email).toBe(email);
  });
});

describe('ids and links', () => {
  it('formats short ids like the Rust License::short_id', () => {
    expect(shortId('0123456789abcdef')).toBe('SZ-0123-4567');
    expect(shortId('3f2a91c0deadbeef')).toBe('SZ-3F2A-91C0');
  });

  it('derives a stable, secret-keyed 64-bit license id per PaymentIntent', async () => {
    const seed = hexToBytes(vector.seed_hex);
    const a1 = await deriveLicenseId(seed, 'pi_A');
    const a2 = await deriveLicenseId(seed, 'pi_A');
    const b = await deriveLicenseId(seed, 'pi_B');
    const otherKey = await deriveLicenseId('11'.repeat(32), 'pi_A');
    expect(a1).toMatch(/^[0-9a-f]{16}$/);
    expect(a1).toBe(a2);
    expect(a1).not.toBe(b);
    expect(a1).not.toBe(otherKey);
  });

  it('percent-encodes the key in deep links (a no-op for the key alphabet)', () => {
    expect(deepLink(' SZ1-ABC ')).toBe('sayzap://activate?key=SZ1-ABC');
    // Emails link to the site's /activate/ page; the key stays in the fragment.
    expect(activateUrl('https://example.com/sayzap-site/', ' SZ1-ABC ')).toBe('https://example.com/sayzap-site/activate/#key=SZ1-ABC');
    expect(activateUrl('https://sayzap.app', 'a b')).toBe('https://sayzap.app/activate/#key=a%20b');
    expect(deepLink('a b&c')).toBe('sayzap://activate?key=a%20b%26c');
  });
});
