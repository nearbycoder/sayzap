// Service configuration, parsed from a plain string map (Workers `env`, Node `process.env`).
// Validation never echoes secret values back in error messages.

import { type Bytes, hexToBytes, isHex } from './bytes.ts';
import { isValidEmail, normalizeEmail } from './email.ts';

export type StripeMode = 'mock' | 'test' | 'live';
export type MailProviderName = 'console' | 'resend' | 'postmark' | 'webhook';

export interface MailConfig {
  provider: MailProviderName;
  /** RFC 5322 From, e.g. `Sayzap <licenses@example.com>`. */
  from: string;
  /** Reply-To (SUPPORT_EMAIL), if any. */
  replyTo: string | null;
  resendApiKey: string | null;
  postmarkServerToken: string | null;
  postmarkMessageStream: string;
  webhookUrl: string | null;
  webhookSecret: string | null;
}

export interface Config {
  stripeMode: StripeMode;
  stripeSecretKey: string;
  stripePublishableKey: string | null;
  stripeWebhookSecret: string;
  /** No trailing slash. `https://api.stripe.com` unless pointed at stripe-mock. */
  stripeApiBase: string;
  price: { amount: number; regularAmount: number; currency: string; label: string };
  /** "Sayzap 1.x lifetime license" (follows LICENSE_MAJOR). */
  productName: string;
  refundDays: number;
  /** 32-byte Ed25519 seed. Secret. */
  licenseSigningKey: Bytes;
  /** Optional guard: the public key the app ships with; issuance refuses to run on a mismatch. */
  licensePublicKeyHex: string | null;
  licenseMajor: number;
  licenseSeats: number;
  /** Normalized origins (`scheme://host[:port]`). */
  allowedOrigins: string[];
  /** No trailing slash. */
  siteUrl: string;
  downloadUrl: string;
  supportEmail: string | null;
  mail: MailConfig;
}

export class ConfigError extends Error {
  readonly problems: string[];
  constructor(problems: string[]) {
    super(`Invalid service configuration:\n  - ${problems.join('\n  - ')}`);
    this.name = 'ConfigError';
    this.problems = problems;
  }
}

export const DEFAULT_SITE_URL = 'https://nearbycoder.github.io/sayzap-site';

/** Parses and validates configuration. Throws `ConfigError` listing every problem found. */
export function loadConfig(env: Readonly<Record<string, unknown>>): Config {
  const problems: string[] = [];
  const get = (name: string): string | undefined => {
    const value = env[name];
    return typeof value === 'string' && value.trim() !== '' ? value.trim() : undefined;
  };
  const int = (name: string, fallback: number, min: number, max: number): number => {
    const raw = get(name);
    if (raw === undefined) return fallback;
    const n = Number(raw);
    if (!/^\d+$/.test(raw) || !Number.isSafeInteger(n) || n < min || n > max) {
      problems.push(`${name} must be an integer between ${min} and ${max}`);
      return fallback;
    }
    return n;
  };
  const url = (name: string, raw: string): string => {
    try {
      const parsed = new URL(raw);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') throw new Error('scheme');
      return raw.replace(/\/+$/, '');
    } catch {
      problems.push(`${name} must be an http(s) URL`);
      return raw;
    }
  };

  // --- Stripe -------------------------------------------------------------------------------
  const modeRaw = get('STRIPE_MODE');
  // When missing/invalid, keep validating against test-mode rules so the error lists what a
  // real deployment needs (never fall back to mock).
  let stripeMode: StripeMode = 'test';
  if (modeRaw === 'mock' || modeRaw === 'test' || modeRaw === 'live') stripeMode = modeRaw;
  else problems.push('STRIPE_MODE is required: one of mock, test, live');
  const mock = stripeMode === 'mock';
  const keyEnv = stripeMode === 'live' ? 'live' : 'test';

  const stripeSecretKey = get('STRIPE_SECRET_KEY') ?? (mock ? 'sk_test_mock' : '');
  if (!stripeSecretKey) problems.push('STRIPE_SECRET_KEY is required');
  else if (!new RegExp(`^(sk|rk)_${keyEnv}_`).test(stripeSecretKey)) {
    problems.push(`STRIPE_SECRET_KEY must be a ${keyEnv}-mode key (sk_${keyEnv}_… or rk_${keyEnv}_…) when STRIPE_MODE=${stripeMode}`);
  }

  const stripePublishableKey = get('STRIPE_PUBLISHABLE_KEY') ?? null;
  if (stripePublishableKey === null && !mock) problems.push('STRIPE_PUBLISHABLE_KEY is required');
  else if (stripePublishableKey !== null && !stripePublishableKey.startsWith(`pk_${keyEnv}_`)) {
    problems.push(`STRIPE_PUBLISHABLE_KEY must start with pk_${keyEnv}_ when STRIPE_MODE=${stripeMode}`);
  }

  const stripeWebhookSecret = get('STRIPE_WEBHOOK_SECRET') ?? (mock ? 'whsec_mock_local_only' : '');
  if (!stripeWebhookSecret) problems.push('STRIPE_WEBHOOK_SECRET is required');
  else if (!stripeWebhookSecret.startsWith('whsec_')) problems.push('STRIPE_WEBHOOK_SECRET must start with whsec_');

  const apiBaseRaw = get('STRIPE_API_BASE');
  let stripeApiBase = 'https://api.stripe.com';
  if (apiBaseRaw !== undefined) stripeApiBase = url('STRIPE_API_BASE', apiBaseRaw);
  else if (mock) problems.push('STRIPE_API_BASE is required when STRIPE_MODE=mock (e.g. http://localhost:4330)');
  if (stripeMode === 'live' && stripeApiBase !== 'https://api.stripe.com') {
    problems.push('STRIPE_API_BASE must be unset (or https://api.stripe.com) when STRIPE_MODE=live');
  }

  // --- Price --------------------------------------------------------------------------------
  const amount = int('PRICE_AMOUNT', 4900, 50, 99_999_999);
  const regularAmount = int('PRICE_REGULAR_AMOUNT', 6900, 50, 99_999_999);
  const currency = (get('PRICE_CURRENCY') ?? 'usd').toLowerCase();
  if (!/^[a-z]{3}$/.test(currency)) problems.push('PRICE_CURRENCY must be a 3-letter ISO currency code');
  const label = get('PRICE_LABEL') ?? (amount < regularAmount ? 'Launch price' : 'Price');

  // --- License ------------------------------------------------------------------------------
  const seedHex = get('LICENSE_SIGNING_KEY');
  let licenseSigningKey: Bytes = new Uint8Array(32);
  if (seedHex === undefined) problems.push('LICENSE_SIGNING_KEY is required (64 hex characters, an Ed25519 seed)');
  else if (!isHex(seedHex, 64)) problems.push('LICENSE_SIGNING_KEY must be exactly 64 hex characters');
  else licenseSigningKey = hexToBytes(seedHex);

  const licensePublicKeyHex = get('LICENSE_PUBLIC_KEY')?.toLowerCase() ?? null;
  if (licensePublicKeyHex !== null && !isHex(licensePublicKeyHex, 64)) {
    problems.push('LICENSE_PUBLIC_KEY must be exactly 64 hex characters');
  }
  const licenseMajor = int('LICENSE_MAJOR', 1, 1, 255);
  const licenseSeats = int('LICENSE_SEATS', 3, 1, 255);
  const refundDays = int('REFUND_DAYS', 14, 0, 365);

  // --- Site, CORS ---------------------------------------------------------------------------
  const allowedOrigins: string[] = [];
  for (const entry of (get('ALLOWED_ORIGINS') ?? '').split(',')) {
    const trimmed = entry.trim();
    if (!trimmed) continue;
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') throw new Error('scheme');
      allowedOrigins.push(parsed.origin);
    } catch {
      problems.push(`ALLOWED_ORIGINS entry is not an http(s) origin: ${JSON.stringify(trimmed)}`);
    }
  }
  const siteUrl = url('SITE_URL', get('SITE_URL') ?? DEFAULT_SITE_URL);
  const downloadUrl = get('DOWNLOAD_URL') !== undefined ? url('DOWNLOAD_URL', get('DOWNLOAD_URL')!) : `${siteUrl}/#download`;
  const supportEmailRaw = get('SUPPORT_EMAIL');
  const supportEmail = supportEmailRaw !== undefined ? normalizeEmail(supportEmailRaw) : null;
  if (supportEmail !== null && !isValidEmail(supportEmail)) problems.push('SUPPORT_EMAIL is not a valid email address');

  // --- Mail ---------------------------------------------------------------------------------
  const providerRaw = (get('MAIL_PROVIDER') ?? 'console').toLowerCase();
  let provider: MailProviderName = 'console';
  if (providerRaw === 'console' || providerRaw === 'resend' || providerRaw === 'postmark' || providerRaw === 'webhook') {
    provider = providerRaw;
  } else {
    problems.push('MAIL_PROVIDER must be one of console, resend, postmark, webhook');
  }
  const fromRaw = get('MAIL_FROM');
  const from = fromRaw ?? 'Sayzap <licenses@example.com>';
  if (/[\r\n]/.test(from) || !/@/.test(from)) problems.push('MAIL_FROM must be an address like "Sayzap <licenses@your-domain>"');
  if ((provider === 'resend' || provider === 'postmark') && fromRaw === undefined) {
    problems.push(`MAIL_FROM is required for MAIL_PROVIDER=${provider} (a sender verified with ${provider})`);
  }
  const resendApiKey = get('RESEND_API_KEY') ?? null;
  if (provider === 'resend' && resendApiKey === null) problems.push('RESEND_API_KEY is required for MAIL_PROVIDER=resend');
  const postmarkServerToken = get('POSTMARK_SERVER_TOKEN') ?? null;
  if (provider === 'postmark' && postmarkServerToken === null) {
    problems.push('POSTMARK_SERVER_TOKEN is required for MAIL_PROVIDER=postmark');
  }
  const webhookUrlRaw = get('MAIL_WEBHOOK_URL');
  const webhookUrl = webhookUrlRaw !== undefined ? url('MAIL_WEBHOOK_URL', webhookUrlRaw) : null;
  if (provider === 'webhook' && webhookUrl === null) problems.push('MAIL_WEBHOOK_URL is required for MAIL_PROVIDER=webhook');

  if (problems.length > 0) throw new ConfigError(problems);

  return {
    stripeMode,
    stripeSecretKey,
    stripePublishableKey,
    stripeWebhookSecret,
    stripeApiBase,
    price: { amount, regularAmount, currency, label },
    productName: `Sayzap ${licenseMajor}.x lifetime license`,
    refundDays,
    licenseSigningKey,
    licensePublicKeyHex,
    licenseMajor,
    licenseSeats,
    allowedOrigins,
    siteUrl,
    downloadUrl,
    supportEmail,
    mail: {
      provider,
      from,
      replyTo: supportEmail,
      resendApiKey,
      postmarkServerToken,
      postmarkMessageStream: get('POSTMARK_MESSAGE_STREAM') ?? 'outbound',
      webhookUrl,
      webhookSecret: get('MAIL_WEBHOOK_SECRET') ?? null,
    },
  };
}
