// Turning a succeeded PaymentIntent into a license record (and the license email).

import { bytesToHex } from './bytes.ts';
import type { Config } from './config.ts';
import { isValidEmail, normalizeEmail } from './email.ts';
import { activateUrl, deepLink, deriveLicenseId, publicKeyFromSeed, shortId, signLicense } from './license.ts';
import type { Mailer } from './mail/mailer.ts';
import { licenseEmail } from './mail/templates.ts';
import type { LicenseRecord, LicenseStore } from './store.ts';

/** The PaymentIntent fields fulfilment reads (webhook payload or a retrieved object). */
export interface PaymentIntentLike {
  id: string;
  livemode: boolean;
  created: number;
  metadata?: Record<string, string> | null;
  receipt_email?: string | null;
}

export class FulfillmentError extends Error {
  readonly code: 'missing_email' | 'signing_key_mismatch';
  constructor(code: FulfillmentError['code'], message: string) {
    super(message);
    this.name = 'FulfillmentError';
    this.code = code;
  }
}

export function isSayzapPaymentIntent(pi: { metadata?: Record<string, string> | null }): boolean {
  return pi.metadata?.product === 'sayzap';
}

/**
 * Public half of the throwaway development/test keypair (DEV_LICENSE_PUBLIC_KEY in
 * crates/sayzap-core/src/licensing.rs). Release builds reject keys it signs.
 */
export const DEV_LICENSE_PUBLIC_KEY = 'c4b7ed084ddc41700a636f069c86c5d5499ae495c38b7d7eb4945881aff808e6';

/**
 * Why the configured signing key (whose public half is `publicKeyHex`) must not be used, or null.
 * With LICENSE_PUBLIC_KEY set the keys must match; live mode must not sign with the dev/test key.
 */
export function signingKeyProblem(config: Config, publicKeyHex: string): string | null {
  if (config.licensePublicKeyHex && publicKeyHex !== config.licensePublicKeyHex) {
    return 'LICENSE_SIGNING_KEY does not match LICENSE_PUBLIC_KEY; refusing to issue keys the app would reject';
  }
  if (config.stripeMode === 'live' && publicKeyHex === DEV_LICENSE_PUBLIC_KEY) {
    return 'STRIPE_MODE=live with the development/test signing key; release builds would reject these keys';
  }
  return null;
}

const keyChecks = new WeakMap<Config, Promise<void>>();

/** Throws (once per config, cached) when `signingKeyProblem` finds a problem. */
export function ensureSigningKeyMatches(config: Config): Promise<void> {
  if (!config.licensePublicKeyHex && config.stripeMode !== 'live') return Promise.resolve();
  let check = keyChecks.get(config);
  if (!check) {
    check = publicKeyFromSeed(config.licenseSigningKey).then((pub) => {
      const problem = signingKeyProblem(config, bytesToHex(pub));
      if (problem) throw new FulfillmentError('signing_key_mismatch', problem);
    });
    keyChecks.set(config, check);
  }
  return check;
}

/**
 * Builds the license for a PaymentIntent. Every input is fixed per PaymentIntent (id-derived
 * license id, `created` as issued_at, metadata email, livemode), and Ed25519 is deterministic, so
 * the same PaymentIntent always yields the same key.
 */
export async function buildLicenseRecord(pi: PaymentIntentLike, config: Config, nowSeconds: number): Promise<LicenseRecord> {
  const email = normalizeEmail(pi.metadata?.email || pi.receipt_email || '');
  if (!isValidEmail(email)) throw new FulfillmentError('missing_email', `PaymentIntent ${pi.id} has no usable email`);
  const licenseIdHex = await deriveLicenseId(config.licenseSigningKey, pi.id);
  const issuedAt = Number.isInteger(pi.created) && pi.created > 0 && pi.created <= 0xffff_ffff ? pi.created : nowSeconds;
  const test = pi.livemode !== true;
  const licenseKey = await signLicense(
    { major: config.licenseMajor, test, issuedAt, licenseIdHex, seats: config.licenseSeats, email },
    config.licenseSigningKey,
  );
  const name = pi.metadata?.name?.trim() || null;
  return {
    licenseId: licenseIdHex,
    shortId: shortId(licenseIdHex),
    paymentIntentId: pi.id,
    email,
    name,
    licenseKey,
    major: config.licenseMajor,
    seats: config.licenseSeats,
    test,
    issuedAt,
    createdAt: nowSeconds,
    emailSentAt: null,
    refunded: false,
  };
}

/** Issues (or returns the already-issued) license for a succeeded PaymentIntent. */
export async function fulfillPaymentIntent(
  deps: { config: Config; store: LicenseStore },
  pi: PaymentIntentLike,
  nowSeconds: number,
): Promise<{ record: LicenseRecord; created: boolean }> {
  const existing = await deps.store.getLicense(pi.id);
  if (existing) return { record: existing, created: false };
  await ensureSigningKeyMatches(deps.config);
  return deps.store.insertLicense(await buildLicenseRecord(pi, deps.config, nowSeconds));
}

export function emailContext(config: Config) {
  return { siteUrl: config.siteUrl, downloadUrl: config.downloadUrl, supportEmail: config.supportEmail, refundDays: config.refundDays };
}

export async function sendLicenseEmail(deps: { config: Config; mailer: Mailer }, record: LicenseRecord): Promise<void> {
  const rendered = licenseEmail({
    ...emailContext(deps.config),
    name: record.name,
    email: record.email,
    licenseKey: record.licenseKey,
    deepLink: deepLink(record.licenseKey),
    activateUrl: activateUrl(deps.config.siteUrl, record.licenseKey),
    shortId: record.shortId,
    test: record.test,
    major: record.major,
    seats: record.seats,
  });
  await deps.mailer.send({ to: record.email, ...rendered, tag: 'license', idempotencyKey: `sayzap-license-${record.paymentIntentId}` });
}
