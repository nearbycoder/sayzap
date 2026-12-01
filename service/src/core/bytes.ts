// Byte and Web Crypto helpers. Web-standard APIs only (TextEncoder, crypto.subtle,
// crypto.getRandomValues) so this runs unchanged on Workers, Node 20+, Deno and Bun.

export type Bytes = Uint8Array<ArrayBuffer>;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function utf8(text: string): Bytes {
  // encode() always returns a fresh ArrayBuffer-backed array; some runtime typings say ArrayBufferLike.
  return encoder.encode(text) as Bytes;
}

export function fromUtf8(bytes: Uint8Array): string {
  return decoder.decode(bytes);
}

export function concatBytes(...parts: Uint8Array[]): Bytes {
  let length = 0;
  for (const part of parts) length += part.length;
  const out = new Uint8Array(length);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

const HEX = '0123456789abcdef';

export function bytesToHex(bytes: Uint8Array): string {
  let out = '';
  for (const b of bytes) out += HEX[b >> 4]! + HEX[b & 15]!;
  return out;
}

export function isHex(text: string, length?: number): boolean {
  if (length !== undefined && text.length !== length) return false;
  return text.length % 2 === 0 && /^[0-9a-fA-F]*$/.test(text);
}

/** Decodes hex; throws on odd length or non-hex characters. */
export function hexToBytes(hex: string): Bytes {
  if (!isHex(hex)) throw new Error('invalid hex string');
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

/**
 * Constant-time equality for byte strings. Only the length is allowed to leak (callers compare
 * fixed-length MACs and hashes).
 */
export function timingSafeEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a[i]! ^ b[i]!;
  return diff === 0;
}

function toBytes(data: Uint8Array | string): Bytes {
  if (typeof data === 'string') return utf8(data);
  // Copy into a fresh ArrayBuffer-backed view: Web Crypto rejects SharedArrayBuffer views.
  return new Uint8Array(data);
}

export async function sha256(data: Uint8Array | string): Promise<Bytes> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', toBytes(data)));
}

export async function sha256Hex(data: Uint8Array | string): Promise<string> {
  return bytesToHex(await sha256(data));
}

export async function hmacSha256(key: Uint8Array | string, data: Uint8Array | string): Promise<Bytes> {
  const cryptoKey = await crypto.subtle.importKey(
    'raw',
    toBytes(key),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    ['sign'],
  );
  return new Uint8Array(await crypto.subtle.sign('HMAC', cryptoKey, toBytes(data)));
}

export function randomBytes(length: number): Bytes {
  const out = new Uint8Array(length);
  crypto.getRandomValues(out);
  return out;
}

const ALNUM = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';

/** Random [A-Za-z0-9] string (rejection sampling, so no modulo bias). */
export function randomAlphanumeric(length: number): string {
  let out = '';
  while (out.length < length) {
    for (const b of randomBytes(length * 2)) {
      if (b < 248 && out.length < length) out += ALNUM[b % 62]!;
    }
  }
  return out;
}
