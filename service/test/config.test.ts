import { describe, expect, it } from 'vitest';
import { ConfigError, loadConfig } from '../src/core/config.ts';
import { isValidEmail, normalizeEmail } from '../src/core/email.ts';
import { ipBucket } from '../src/core/http.ts';
import { testEnv } from './helpers.ts';

function problems(env: Record<string, string | undefined>): string[] {
  try {
    loadConfig(env);
    return [];
  } catch (err) {
    if (err instanceof ConfigError) return err.problems;
    throw err;
  }
}

describe('loadConfig', () => {
  it('applies the documented defaults', () => {
    const config = loadConfig(testEnv());
    expect(config.price).toEqual({ amount: 4900, regularAmount: 6900, currency: 'usd', label: 'Launch price' });
    expect(config.licenseMajor).toBe(1);
    expect(config.licenseSeats).toBe(3);
    expect(config.refundDays).toBe(14);
    expect(config.productName).toBe('Sayzap 1.x lifetime license');
    expect(config.stripeApiBase).toBe('https://api.stripe.com');
    expect(config.mail.provider).toBe('console');
    expect(config.siteUrl).toBe('https://sayzap.example/site');
    expect(config.downloadUrl).toBe('https://sayzap.example/site/#download');
    expect(config.allowedOrigins).toEqual(['https://sayzap.example', 'http://localhost:4321']);
    expect(config.licenseSigningKey).toHaveLength(32);
  });

  it('requires STRIPE_MODE', () => {
    expect(problems(testEnv({ STRIPE_MODE: undefined }))).toContain('STRIPE_MODE is required: one of mock, test, live');
    expect(problems(testEnv({ STRIPE_MODE: 'prod' }))).toHaveLength(1);
  });

  it('requires secrets outside mock mode and checks their mode prefixes', () => {
    const p = problems(testEnv({ STRIPE_SECRET_KEY: undefined, STRIPE_PUBLISHABLE_KEY: undefined, STRIPE_WEBHOOK_SECRET: undefined, LICENSE_SIGNING_KEY: undefined }));
    expect(p).toEqual(
      expect.arrayContaining([
        'STRIPE_SECRET_KEY is required',
        'STRIPE_PUBLISHABLE_KEY is required',
        'STRIPE_WEBHOOK_SECRET is required',
        expect.stringContaining('LICENSE_SIGNING_KEY is required'),
      ]),
    );
    expect(problems(testEnv({ STRIPE_SECRET_KEY: 'sk_live_abc' }))).toEqual([expect.stringContaining('test-mode key')]);
    expect(problems(testEnv({ STRIPE_MODE: 'live' }))).toEqual(
      expect.arrayContaining([expect.stringContaining('live-mode key'), expect.stringContaining('pk_live_')]),
    );
    expect(problems(testEnv({ STRIPE_WEBHOOK_SECRET: 'not-whsec' }))).toEqual(['STRIPE_WEBHOOK_SECRET must start with whsec_']);
    expect(problems(testEnv({ STRIPE_SECRET_KEY: 'rk_test_restricted' }))).toEqual([]);
  });

  it('never echoes secret values in problems', () => {
    const secretish = 'sk_live_TOPSECRET';
    const seed = 'zz'.repeat(32);
    const p = problems(testEnv({ STRIPE_SECRET_KEY: secretish, LICENSE_SIGNING_KEY: seed, STRIPE_WEBHOOK_SECRET: 'whsecSECRET' }));
    expect(p.length).toBeGreaterThan(0);
    expect(p.join(' ')).not.toMatch(/TOPSECRET|zzzz|whsecSECRET/);
  });

  it('mock mode needs STRIPE_API_BASE and defaults the other Stripe values', () => {
    expect(problems({ STRIPE_MODE: 'mock', LICENSE_SIGNING_KEY: 'ab'.repeat(32) })).toEqual([expect.stringContaining('STRIPE_API_BASE is required')]);
    const config = loadConfig({ STRIPE_MODE: 'mock', STRIPE_API_BASE: 'http://localhost:4330/', LICENSE_SIGNING_KEY: 'ab'.repeat(32) });
    expect(config.stripeApiBase).toBe('http://localhost:4330');
    expect(config.stripePublishableKey).toBeNull();
    expect(config.stripeSecretKey.startsWith('sk_test_')).toBe(true);
    expect(config.stripeWebhookSecret.startsWith('whsec_')).toBe(true);
  });

  it('live mode refuses a custom STRIPE_API_BASE', () => {
    const env = testEnv({ STRIPE_MODE: 'live', STRIPE_SECRET_KEY: 'sk_live_1', STRIPE_PUBLISHABLE_KEY: 'pk_live_1', STRIPE_API_BASE: 'http://localhost:4330' });
    expect(problems(env)).toEqual([expect.stringContaining('STRIPE_API_BASE must be unset')]);
  });

  it('validates numbers, currency, keys, origins and URLs', () => {
    expect(problems(testEnv({ PRICE_AMOUNT: '49.00' }))).toEqual([expect.stringContaining('PRICE_AMOUNT')]);
    expect(problems(testEnv({ PRICE_AMOUNT: '10' }))).toEqual([expect.stringContaining('PRICE_AMOUNT')]);
    expect(problems(testEnv({ PRICE_CURRENCY: 'dollars' }))).toEqual([expect.stringContaining('PRICE_CURRENCY')]);
    expect(problems(testEnv({ LICENSE_MAJOR: '0' }))).toEqual([expect.stringContaining('LICENSE_MAJOR')]);
    expect(problems(testEnv({ LICENSE_SEATS: '300' }))).toEqual([expect.stringContaining('LICENSE_SEATS')]);
    expect(problems(testEnv({ LICENSE_SIGNING_KEY: 'abc' }))).toEqual(['LICENSE_SIGNING_KEY must be exactly 64 hex characters']);
    expect(problems(testEnv({ LICENSE_PUBLIC_KEY: 'abc' }))).toEqual(['LICENSE_PUBLIC_KEY must be exactly 64 hex characters']);
    expect(problems(testEnv({ ALLOWED_ORIGINS: 'https://ok.example, ftp://nope' }))).toEqual([expect.stringContaining('ftp://nope')]);
    expect(problems(testEnv({ SITE_URL: 'not a url' }))).toEqual(['SITE_URL must be an http(s) URL']);
    expect(problems(testEnv({ SUPPORT_EMAIL: 'nope' }))).toEqual(['SUPPORT_EMAIL is not a valid email address']);
  });

  it('normalizes ALLOWED_ORIGINS to bare origins', () => {
    const config = loadConfig(testEnv({ ALLOWED_ORIGINS: ' https://nearbycoder.github.io/sayzap-site/ ,http://localhost:4321,, ' }));
    expect(config.allowedOrigins).toEqual(['https://nearbycoder.github.io', 'http://localhost:4321']);
  });

  it('checks mail provider settings', () => {
    expect(problems(testEnv({ MAIL_PROVIDER: 'smtp' }))).toEqual([expect.stringContaining('MAIL_PROVIDER')]);
    expect(problems(testEnv({ MAIL_PROVIDER: 'resend' }))).toEqual(
      expect.arrayContaining([expect.stringContaining('MAIL_FROM is required'), 'RESEND_API_KEY is required for MAIL_PROVIDER=resend']),
    );
    expect(problems(testEnv({ MAIL_PROVIDER: 'postmark', MAIL_FROM: 'a@b.co' }))).toEqual(['POSTMARK_SERVER_TOKEN is required for MAIL_PROVIDER=postmark']);
    expect(problems(testEnv({ MAIL_PROVIDER: 'webhook' }))).toEqual(['MAIL_WEBHOOK_URL is required for MAIL_PROVIDER=webhook']);
    expect(problems(testEnv({ MAIL_FROM: 'Sayzap <a@b.co>\r\nBcc: x@y.z' }))).toEqual([expect.stringContaining('MAIL_FROM')]);
    const config = loadConfig(testEnv({ MAIL_PROVIDER: 'postmark', MAIL_FROM: 'a@b.co', POSTMARK_SERVER_TOKEN: 't', SUPPORT_EMAIL: 'Help@Sayzap.test' }));
    expect(config.mail).toMatchObject({ provider: 'postmark', replyTo: 'help@sayzap.test', postmarkMessageStream: 'outbound' });
  });

  it('ignores non-string bindings in the env object (e.g. the KV namespace on Workers)', () => {
    expect(() => loadConfig({ ...testEnv(), LICENSES: { get() {} } })).not.toThrow();
  });
});

describe('email validation', () => {
  it.each(['buyer@example.com', 'first.last+tag@sub.example.co.uk', 'x@b.co', 'üñî@exämple.de', "o'brien@example.ie"])('accepts %s', (email) => {
    expect(isValidEmail(normalizeEmail(email))).toBe(true);
  });

  it.each(['', 'plain', '@example.com', 'a@', 'a@b', 'a@b.c', 'a@@b.co', 'a b@c.co', 'a@b..co', '.a@b.co', 'a.@b.co', 'a..b@c.co', 'a@-b.co', 'a@b.123', '"a"@b.co', 'a@[1.2.3.4]', 'a\u0000@b.co'])(
    'rejects %j',
    (email) => {
      expect(isValidEmail(email)).toBe(false);
    },
  );

  it('enforces the license format limit of 254 bytes', () => {
    expect(isValidEmail(`${'a'.repeat(64)}@${'b'.repeat(60)}.${'c'.repeat(60)}.${'d'.repeat(60)}.com`)).toBe(true);
    expect(isValidEmail(`${'a'.repeat(64)}@${'b'.repeat(63)}.${'c'.repeat(63)}.${'d'.repeat(58)}.com`)).toBe(false);
  });
});

describe('ipBucket', () => {
  it.each([
    ['203.0.113.7', '203.0.113.7'],
    ['::ffff:203.0.113.7', '203.0.113.7'],
    ['2001:db8:1:2:3:4:5:6', '2001:db8:1:2::/64'],
    ['2001:0db8:0001:0002::1', '2001:db8:1:2::/64'],
    ['2001:db8::1', '2001:db8:0:0::/64'],
    ['[2001:db8:1:2::9]', '2001:db8:1:2::/64'],
    ['fe80::1%en0', 'fe80:0:0:0::/64'],
    ['::1', '0:0:0:0::/64'],
    ['', 'unknown'],
    [null, 'unknown'],
    ['not an ip <script>', 'notanipscript'],
  ])('%j → %j', (ip, bucket) => {
    expect(ipBucket(ip)).toBe(bucket);
  });
});
