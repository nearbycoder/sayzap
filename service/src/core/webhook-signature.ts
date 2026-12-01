// Stripe webhook signatures (https://docs.stripe.com/webhooks#verify-manually), with Web Crypto.
//
//   Stripe-Signature: t=1700000000,v1=<hex HMAC-SHA256(secret, "{t}.{raw body}")>[,v1=…][,v0=…]
//
// The key is the whole endpoint secret string (`whsec_…`) as UTF-8. Several v1 values appear while
// a secret is being rolled; any one matching is enough. Other schemes (v0) are ignored.

import { bytesToHex, concatBytes, hexToBytes, hmacSha256, isHex, timingSafeEqual, utf8 } from './bytes.ts';

export const DEFAULT_TOLERANCE_SECONDS = 300;

export type SignatureFailure =
  | 'missing_header'
  | 'malformed_header'
  | 'no_v1_signature'
  | 'signature_mismatch'
  | 'timestamp_out_of_tolerance';

export type SignatureCheck = { ok: true; timestamp: number } | { ok: false; reason: SignatureFailure };

function toBytes(payload: Uint8Array | string): Uint8Array {
  return typeof payload === 'string' ? utf8(payload) : payload;
}

/** Hex HMAC-SHA256 of `"{timestamp}.{payload}"`, as Stripe computes it. */
export async function computeSignature(secret: string, timestamp: number, payload: Uint8Array | string): Promise<string> {
  const message = concatBytes(utf8(`${timestamp}.`), toBytes(payload));
  return bytesToHex(await hmacSha256(utf8(secret), message));
}

/** Builds a `Stripe-Signature` header value for `payload`, exactly like Stripe does. */
export async function signPayload(
  secret: string,
  payload: Uint8Array | string,
  timestamp: number = Math.floor(Date.now() / 1000),
): Promise<string> {
  return `t=${timestamp},v1=${await computeSignature(secret, timestamp, payload)}`;
}

export function parseSignatureHeader(header: string): { timestamp: number; v1: string[] } | null {
  let timestamp: number | null = null;
  const v1: string[] = [];
  for (const item of header.split(',')) {
    const eq = item.indexOf('=');
    if (eq < 0) continue;
    const key = item.slice(0, eq).trim();
    const value = item.slice(eq + 1).trim();
    if (key === 't') {
      if (!/^\d{1,12}$/.test(value)) return null;
      timestamp = Number(value);
    } else if (key === 'v1') {
      v1.push(value);
    }
  }
  if (timestamp === null) return null;
  return { timestamp, v1 };
}

/**
 * Verifies a `Stripe-Signature` header against the raw request body. The HMAC comparison is
 * constant-time; the timestamp must be within `toleranceSeconds` of now (either direction).
 */
export async function verifySignature(opts: {
  payload: Uint8Array | string;
  header: string | null | undefined;
  secret: string;
  toleranceSeconds?: number;
  nowSeconds?: number;
}): Promise<SignatureCheck> {
  const { header, secret } = opts;
  if (!header) return { ok: false, reason: 'missing_header' };
  const parsed = parseSignatureHeader(header);
  if (!parsed) return { ok: false, reason: 'malformed_header' };
  if (parsed.v1.length === 0) return { ok: false, reason: 'no_v1_signature' };

  const expected = hexToBytes(await computeSignature(secret, parsed.timestamp, opts.payload));
  let matched = false;
  for (const candidate of parsed.v1) {
    if (!isHex(candidate, 64)) continue;
    // Evaluate every candidate (no early exit) and combine with a non-short-circuit OR.
    matched = timingSafeEqual(expected, hexToBytes(candidate)) || matched;
  }
  if (!matched) return { ok: false, reason: 'signature_mismatch' };

  const tolerance = opts.toleranceSeconds ?? DEFAULT_TOLERANCE_SECONDS;
  const now = opts.nowSeconds ?? Math.floor(Date.now() / 1000);
  if (tolerance > 0 && Math.abs(now - parsed.timestamp) > tolerance) {
    return { ok: false, reason: 'timestamp_out_of_tolerance' };
  }
  return { ok: true, timestamp: parsed.timestamp };
}
