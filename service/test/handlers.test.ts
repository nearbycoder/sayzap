import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { LIMITS } from '../src/core/app.ts';
import { bytesToHex } from '../src/core/bytes.ts';
import { loadConfig } from '../src/core/config.ts';
import { DEV_LICENSE_PUBLIC_KEY, signingKeyProblem } from '../src/core/fulfillment.ts';
import { verifyLicenseKey } from '../src/core/license.ts';
import { STRIPE_API_VERSION } from '../src/core/stripe.ts';
import { chargeRefunded, harness, SITE_ORIGIN, stripeEvent, succeed, testEnv } from './helpers.ts';

describe('GET /v1/config', () => {
  it('returns the contract shape', async () => {
    const h = await harness();
    const res = await h.call('/v1/config');
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({
      mode: 'test',
      publishableKey: 'pk_test_123',
      price: { amount: 4900, regularAmount: 6900, currency: 'usd', label: 'Launch price' },
      product: 'Sayzap 1.x lifetime license',
      refundDays: 14,
    });
    expect(res.headers.get('cache-control')).toBe('public, max-age=60');
  });

  it('reflects price, major and refund configuration', async () => {
    const h = await harness({ PRICE_AMOUNT: '6900', PRICE_CURRENCY: 'EUR', LICENSE_MAJOR: '2', REFUND_DAYS: '30' });
    const body = (await (await h.call('/v1/config')).json()) as Record<string, any>;
    expect(body.price).toEqual({ amount: 6900, regularAmount: 6900, currency: 'eur', label: 'Price' });
    expect(body.product).toBe('Sayzap 2.x lifetime license');
    expect(body.refundDays).toBe(30);
  });
});

describe('POST /v1/checkout', () => {
  it('creates a PaymentIntent with exactly the contract parameters', async () => {
    const h = await harness();
    const res = await h.postJson('/v1/checkout', { email: '  Ada.Lovelace@Example.COM ', name: 'Ada Lovelace' });
    expect(res.status).toBe(200);
    const body = (await res.json()) as Record<string, unknown>;
    expect(body).toEqual({
      paymentIntentId: 'pi_fake1abc',
      clientSecret: 'pi_fake1abc_secret_1xyz',
      publishableKey: 'pk_test_123',
      amount: 4900,
      currency: 'usd',
      mode: 'test',
    });

    const [request] = h.stripe.requests;
    expect(request!.method).toBe('POST');
    expect(request!.url.href).toBe('https://api.stripe.com/v1/payment_intents');
    expect(request!.headers.get('authorization')).toBe('Bearer sk_test_123');
    expect(request!.headers.get('stripe-version')).toBe(STRIPE_API_VERSION);
    expect(request!.headers.get('content-type')).toBe('application/x-www-form-urlencoded');
    expect(request!.headers.get('idempotency-key')).toMatch(/^sayzap-checkout-[0-9a-f-]{36}$/);
    expect(Object.fromEntries(request!.form)).toEqual({
      amount: '4900',
      currency: 'usd',
      'automatic_payment_methods[enabled]': 'true',
      receipt_email: 'ada.lovelace@example.com',
      description: 'Sayzap 1.x lifetime license',
      'metadata[product]': 'sayzap',
      'metadata[major]': '1',
      'metadata[email]': 'ada.lovelace@example.com',
      'metadata[name]': 'Ada Lovelace',
    });

    const stored = await h.store.getCheckout('pi_fake1abc');
    expect(stored).toMatchObject({ paymentIntentId: 'pi_fake1abc', emailNormalized: 'ada.lovelace@example.com', name: 'Ada Lovelace', mode: 'test' });
    expect(stored!.clientSecretHash).toMatch(/^[0-9a-f]{64}$/);
    expect(JSON.stringify(stored)).not.toContain('secret_1xyz');
  });

  it('omits metadata[name] when no name is given and cleans control characters', async () => {
    const h = await harness();
    await h.postJson('/v1/checkout', { email: 'a@b.co' });
    expect(h.stripe.requests[0]!.form.has('metadata[name]')).toBe(false);
    await h.postJson('/v1/checkout', { email: 'a@b.co', name: ' Bob\u0000\n  Smith‮ ' });
    expect(h.stripe.requests[1]!.form.get('metadata[name]')).toBe('Bob Smith');
  });

  it.each([[''], ['nope'], ['a@b'], ['a@@b.co'], ['a b@c.co'], ['<a@b.co>'], [`${'a'.repeat(250)}@b.co`], [42], [null]])(
    'rejects invalid email %j with 400 invalid_email',
    async (email) => {
      const h = await harness();
      const res = await h.postJson('/v1/checkout', { email });
      expect(res.status).toBe(400);
      expect(await res.json()).toEqual({ error: 'invalid_email' });
      expect(h.stripe.requests).toHaveLength(0);
    },
  );

  it('requires a JSON body', async () => {
    const h = await harness();
    const form = await h.call('/v1/checkout', { method: 'POST', headers: { 'content-type': 'text/plain' }, body: '{"email":"a@b.co"}' });
    expect(form.status).toBe(415);
    expect(await form.json()).toEqual({ error: 'unsupported_media_type' });
    const broken = await h.call('/v1/checkout', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{nope' });
    expect(broken.status).toBe(400);
    expect(await broken.json()).toEqual({ error: 'invalid_json' });
    const array = await h.postJson('/v1/checkout', ['a@b.co']);
    expect(array.status).toBe(400);
  });

  it('maps a Stripe receipt_email rejection to invalid_email', async () => {
    const h = await harness();
    h.stripe.failures.push(400);
    h.stripe.failureBody = { error: { type: 'invalid_request_error', param: 'receipt_email', message: 'Invalid email address' } };
    const res = await h.postJson('/v1/checkout', { email: 'weird@example.com' });
    expect(res.status).toBe(400);
    expect(await res.json()).toEqual({ error: 'invalid_email' });
  });

  it('retries transient Stripe failures with the same idempotency key, then gives up with 502', async () => {
    const h = await harness();
    h.stripe.failures.push(500, 503);
    const ok = await h.postJson('/v1/checkout', { email: 'a@b.co' });
    expect(ok.status).toBe(200);
    expect(h.stripe.requests).toHaveLength(3);
    const keys = new Set(h.stripe.requests.map((r) => r.headers.get('idempotency-key')));
    expect(keys.size).toBe(1);

    h.stripe.failures.push(500, 500, 500);
    const failed = await h.postJson('/v1/checkout', { email: 'a@b.co' });
    expect(failed.status).toBe(502);
    expect(await failed.json()).toEqual({ error: 'payment_provider_error' });
  });

  it('does not retry Stripe client errors', async () => {
    const h = await harness();
    h.stripe.failures.push(402);
    h.stripe.failureBody = { error: { type: 'card_error', message: 'nope' } };
    const res = await h.postJson('/v1/checkout', { email: 'a@b.co' });
    expect(res.status).toBe(502);
    expect(h.stripe.requests).toHaveLength(1);
  });

  it(`rate-limits to ${LIMITS.checkoutPerIpPerHour} PaymentIntents per IP per hour`, async () => {
    const h = await harness();
    for (let i = 0; i < LIMITS.checkoutPerIpPerHour; i++) {
      expect((await h.postJson('/v1/checkout', { email: 'a@b.co' }, { ip: '198.51.100.1' })).status).toBe(200);
    }
    const limited = await h.postJson('/v1/checkout', { email: 'a@b.co' }, { ip: '198.51.100.1' });
    expect(limited.status).toBe(429);
    expect(await limited.json()).toEqual({ error: 'rate_limited' });
    expect((await h.postJson('/v1/checkout', { email: 'a@b.co' }, { ip: '198.51.100.2' })).status).toBe(200);
    h.clock.advance(3600);
    expect((await h.postJson('/v1/checkout', { email: 'a@b.co' }, { ip: '198.51.100.1' })).status).toBe(200);
  });
});

describe('POST /v1/webhook: payment_intent.succeeded', () => {
  it('issues a verifiable license, stores it and emails it', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout('Buyer@Example.com', 'Ada');
    const event = succeed(h, paymentIntentId);
    const res = await h.deliver(event);
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ received: true });

    const record = await h.store.getLicense(paymentIntentId);
    expect(record).toMatchObject({ paymentIntentId, email: 'buyer@example.com', name: 'Ada', major: 1, seats: 3, test: true, refunded: false });
    expect(record!.emailSentAt).toBe(h.clock.seconds());

    const decoded = await verifyLicenseKey(record!.licenseKey, h.publicKeyHex, 1);
    expect(decoded).toMatchObject({ major: 1, seats: 3, test: true, email: 'buyer@example.com', licenseIdHex: record!.licenseId });
    expect(decoded.issuedAt).toBe(h.stripe.intents.get(paymentIntentId)!.created);

    expect(h.mailer.sent).toHaveLength(1);
    const email = h.mailer.sent[0]!;
    expect(email.to).toBe('buyer@example.com');
    expect(email.tag).toBe('license');
    expect(email.idempotencyKey).toBe(`sayzap-license-${paymentIntentId}`);
    expect(email.subject).toBe(`[TEST] Your Sayzap license key (${record!.shortId})`);
    expect(email.text).toContain(record!.licenseKey);
    expect(email.text).toContain(`sayzap://activate?key=${record!.licenseKey}`);

    const license = await h.getLicense(paymentIntentId, clientSecret);
    expect(await license.json()).toEqual({
      status: 'issued',
      licenseKey: record!.licenseKey,
      deepLink: `sayzap://activate?key=${record!.licenseKey}`,
      email: 'buyer@example.com',
      shortId: record!.shortId,
      test: true,
    });
  });

  it('issues exactly one license per PaymentIntent, even when the event is delivered twice', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    const event = succeed(h, paymentIntentId);
    await h.deliver(event);
    const first = await h.store.getLicense(paymentIntentId);
    await h.deliver(event);
    await h.deliver({ ...event, id: 'evt_another_delivery' });
    expect(await h.store.getLicense(paymentIntentId)).toEqual(first);
    expect(h.mailer.sent).toHaveLength(1);
    expect(await h.store.findLicensesByEmail('buyer@example.com')).toHaveLength(1);
  });

  it('derives the same key for a PaymentIntent even if the store lost the first write', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    const event = succeed(h, paymentIntentId);
    await h.deliver(event);
    const first = (await h.store.getLicense(paymentIntentId))!.licenseKey;

    // A second service with an empty store (e.g. another KV location before replication).
    const other = await harness({ LICENSE_SIGNING_KEY: bytesToHex(h.config.licenseSigningKey) });
    other.clock.ms = h.clock.ms;
    await other.deliver(event);
    expect((await other.store.getLicense(paymentIntentId))!.licenseKey).toBe(first);
  });

  it('gives different PaymentIntents different license ids', async () => {
    const h = await harness();
    const a = await h.checkout('same@example.com');
    const b = await h.checkout('same@example.com');
    await h.deliver(succeed(h, a.paymentIntentId));
    await h.deliver(succeed(h, b.paymentIntentId));
    const ra = (await h.store.getLicense(a.paymentIntentId))!;
    const rb = (await h.store.getLicense(b.paymentIntentId))!;
    expect(ra.licenseId).not.toBe(rb.licenseId);
    expect(ra.licenseKey).not.toBe(rb.licenseKey);
  });

  it('falls back to receipt_email when metadata has no email', async () => {
    const h = await harness();
    const event = stripeEvent('payment_intent.succeeded', {
      id: 'pi_manual123',
      object: 'payment_intent',
      livemode: false,
      created: h.clock.seconds(),
      metadata: { product: 'sayzap' },
      receipt_email: 'Receipt@Example.com',
    });
    expect((await h.deliver(event)).status).toBe(200);
    expect((await h.store.getLicense('pi_manual123'))!.email).toBe('receipt@example.com');
  });

  it('returns 500 (so Stripe retries) when no email can be found', async () => {
    const h = await harness();
    const event = stripeEvent('payment_intent.succeeded', { id: 'pi_noemail', livemode: false, created: 1, metadata: { product: 'sayzap' } });
    const res = await h.deliver(event);
    expect(res.status).toBe(500);
    expect(await h.store.getLicense('pi_noemail')).toBeNull();
  });

  it('ignores PaymentIntents that are not Sayzap purchases', async () => {
    const h = await harness();
    const event = stripeEvent('payment_intent.succeeded', { id: 'pi_other', livemode: false, created: 1, metadata: {}, receipt_email: 'x@y.co' });
    const res = await h.deliver(event);
    expect(res.status).toBe(200);
    expect(await h.store.getLicense('pi_other')).toBeNull();
    expect(h.mailer.sent).toHaveLength(0);
  });

  it('ignores live events on a test-mode endpoint (and vice versa)', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    const res = await h.deliver(succeed(h, paymentIntentId, { livemode: true }));
    expect(res.status).toBe(200);
    expect(await h.store.getLicense(paymentIntentId)).toBeNull();

    const live = await harness({ STRIPE_MODE: 'live', STRIPE_SECRET_KEY: 'sk_live_123', STRIPE_PUBLISHABLE_KEY: 'pk_live_123' });
    live.stripe.livemode = true;
    const purchase = await live.checkout();
    await live.deliver(succeed(live, purchase.paymentIntentId, { livemode: false }));
    expect(await live.store.getLicense(purchase.paymentIntentId)).toBeNull();
    await live.deliver(succeed(live, purchase.paymentIntentId, { livemode: true }));
    const record = await live.store.getLicense(purchase.paymentIntentId);
    expect(record!.test).toBe(false);
    expect((await verifyLicenseKey(record!.licenseKey, live.publicKeyHex)).test).toBe(false);
    expect(live.mailer.sent[0]!.subject).toBe(`Your Sayzap license key (${record!.shortId})`);
  });

  it('keeps the license and asks Stripe to retry when the email fails', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const event = succeed(h, paymentIntentId);
    h.mailer.failNext = 1;
    const failed = await h.deliver(event);
    expect(failed.status).toBe(500);
    expect(await failed.json()).toEqual({ error: 'email_failed' });
    const record = await h.store.getLicense(paymentIntentId);
    expect(record!.emailSentAt).toBeNull();
    expect(((await (await h.getLicense(paymentIntentId, clientSecret)).json()) as { status: string }).status).toBe('issued');

    const retried = await h.deliver(event);
    expect(retried.status).toBe(200);
    expect(h.mailer.sent).toHaveLength(1);
    expect((await h.store.getLicense(paymentIntentId))!.licenseKey).toBe(record!.licenseKey);
    expect((await h.store.getLicense(paymentIntentId))!.emailSentAt).not.toBeNull();
  });

  it('refuses to issue with a signing key that does not match LICENSE_PUBLIC_KEY', async () => {
    const h = await harness({ LICENSE_PUBLIC_KEY: '00'.repeat(32) });
    const { paymentIntentId } = await h.checkout();
    const res = await h.deliver(succeed(h, paymentIntentId));
    expect(res.status).toBe(500);
    expect(await h.store.getLicense(paymentIntentId)).toBeNull();

    const good = await harness();
    const matched = await harness({ LICENSE_SIGNING_KEY: bytesToHex(good.config.licenseSigningKey), LICENSE_PUBLIC_KEY: good.publicKeyHex });
    const purchase = await matched.checkout();
    expect((await matched.deliver(succeed(matched, purchase.paymentIntentId))).status).toBe(200);
  });

  it('refuses to sell keys signed with the development/test key in live mode', async () => {
    // Keep the constant in sync with the app's DEV_LICENSE_PUBLIC_KEY.
    const rust = readFileSync(fileURLToPath(new URL('../../crates/sayzap-core/src/licensing.rs', import.meta.url)), 'utf8');
    expect(rust).toContain(`pub const DEV_LICENSE_PUBLIC_KEY: &str = "${DEV_LICENSE_PUBLIC_KEY}";`);

    const live = loadConfig(testEnv({ STRIPE_MODE: 'live', STRIPE_SECRET_KEY: 'sk_live_1', STRIPE_PUBLISHABLE_KEY: 'pk_live_1' }));
    expect(signingKeyProblem(live, DEV_LICENSE_PUBLIC_KEY)).toMatch(/development\/test signing key/);
    expect(signingKeyProblem(live, 'ab'.repeat(32))).toBeNull();
    expect(signingKeyProblem(loadConfig(testEnv()), DEV_LICENSE_PUBLIC_KEY)).toBeNull(); // fine in test mode
    expect(signingKeyProblem(loadConfig(testEnv({ LICENSE_PUBLIC_KEY: 'cd'.repeat(32) })), 'ab'.repeat(32))).toMatch(/does not match/);
  });
});

describe('POST /v1/webhook: signatures and other events', () => {
  it('rejects missing, wrong and stale signatures with 400', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    const event = succeed(h, paymentIntentId);
    const unsigned = await h.call('/v1/webhook', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(event) });
    expect(unsigned.status).toBe(400);
    expect(await unsigned.json()).toEqual({ error: 'invalid_signature' });
    expect((await h.deliver(event, { secret: 'whsec_wrong' })).status).toBe(400);
    expect((await h.deliver(event, { timestamp: h.clock.seconds() - 301 })).status).toBe(400);
    expect((await h.deliver(event, { timestamp: h.clock.seconds() - 299 })).status).toBe(200);
  });

  it('rejects a validly signed body that is not an event', async () => {
    const h = await harness();
    expect((await h.deliver({ hello: 'world' })).status).toBe(400);
  });

  it('acknowledges other event types without doing anything', async () => {
    const h = await harness();
    const res = await h.deliver(stripeEvent('customer.created', { id: 'cus_1' }));
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ received: true });
  });

  it('charge.refunded marks a full refund', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    await h.deliver(succeed(h, paymentIntentId));
    const res = await h.deliver(chargeRefunded(paymentIntentId));
    expect(res.status).toBe(200);
    expect(await h.store.getLicense(paymentIntentId)).toMatchObject({ refunded: true, amountRefunded: 4900, refundChargeId: 'ch_test_1' });
  });

  it('charge.refunded records a partial refund without marking the license refunded', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    await h.deliver(succeed(h, paymentIntentId));
    await h.deliver(chargeRefunded(paymentIntentId, { fully: false, amountRefunded: 2000 }));
    expect(await h.store.getLicense(paymentIntentId)).toMatchObject({ refunded: false, amountRefunded: 2000 });
  });

  it('charge.refunded for an unknown PaymentIntent is acknowledged', async () => {
    const h = await harness();
    expect((await h.deliver(chargeRefunded('pi_unknown'))).status).toBe(200);
    expect((await h.deliver(stripeEvent('charge.refunded', { id: 'ch_1', refunded: true, payment_intent: null }))).status).toBe(200);
  });

  it('charge.refunded accepts an expanded payment_intent object', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    await h.deliver(succeed(h, paymentIntentId));
    await h.deliver(stripeEvent('charge.refunded', { id: 'ch_2', refunded: true, amount_refunded: 4900, payment_intent: { id: paymentIntentId } }));
    expect((await h.store.getLicense(paymentIntentId))!.refunded).toBe(true);
  });
});

describe('GET /v1/license', () => {
  it('validates parameters', async () => {
    const h = await harness();
    expect((await h.call('/v1/license')).status).toBe(400);
    expect((await h.call('/v1/license?payment_intent=pi_1')).status).toBe(400);
    expect((await h.call('/v1/license?payment_intent=cus_1&client_secret=x')).status).toBe(400);
    expect((await h.call('/v1/license?payment_intent=pi_1&client_secret=a%20b')).status).toBe(400);
  });

  it('answers 403 for an unknown PaymentIntent or a wrong client_secret', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const unknown = await h.getLicense('pi_unknown', clientSecret);
    expect(unknown.status).toBe(403);
    expect(await unknown.json()).toEqual({ error: 'forbidden' });
    expect((await h.getLicense(paymentIntentId, `${clientSecret}x`)).status).toBe(403);
    const other = await h.checkout();
    expect((await h.getLicense(paymentIntentId, other.clientSecret)).status).toBe(403);
  });

  it("also accepts Stripe's return_url parameter name payment_intent_client_secret", async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const stripeStyle = await h.call(`/v1/license?payment_intent=${paymentIntentId}&payment_intent_client_secret=${clientSecret}&redirect_status=succeeded`);
    expect(stripeStyle.status).toBe(200);
    expect(await stripeStyle.json()).toEqual({ status: 'pending' });
    expect((await h.call(`/v1/license?payment_intent=${paymentIntentId}&payment_intent_client_secret=wrong`)).status).toBe(403);
  });

  it('keeps raw client IPs out of storage', async () => {
    const h = await harness();
    await h.postJson('/v1/recover', { email: 'x@example.com' }, { ip: '198.51.100.77' });
    await h.postJson('/v1/checkout', { email: 'x@example.com' }, { ip: '198.51.100.77' });
    const kv = (h.store as unknown as { kv: { entries: Map<string, unknown> } }).kv;
    const keys = [...kv.entries.keys()];
    expect(keys.some((k) => k.startsWith('rl:recover:ip:'))).toBe(true);
    expect(keys.join(' ')).not.toContain('198.51.100.77');
  });

  it('is pending until the payment succeeds', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const res = await h.getLicense(paymentIntentId, clientSecret);
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ status: 'pending' });
    expect(res.headers.get('cache-control')).toBe('no-store');
  });

  it('fulfils from Stripe when the success page beats the webhook; the webhook then only emails', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const event = succeed(h, paymentIntentId); // Stripe now reports status=succeeded
    const polled = (await (await h.getLicense(paymentIntentId, clientSecret)).json()) as Record<string, unknown>;
    expect(polled.status).toBe('issued');
    expect(h.mailer.sent).toHaveLength(0);

    await h.deliver(event);
    expect(h.mailer.sent).toHaveLength(1);
    expect(h.mailer.sent[0]!.text).toContain(polled.licenseKey as string);
    expect((await h.store.getLicense(paymentIntentId))!.licenseKey).toBe(polled.licenseKey);
  });

  it(`asks Stripe at most once per ${LIMITS.stripePollIntervalMs} ms per PaymentIntent`, async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    const lookups = () => h.stripe.requests.filter((r) => r.method === 'GET').length;
    await h.getLicense(paymentIntentId, clientSecret);
    await h.getLicense(paymentIntentId, clientSecret);
    expect(lookups()).toBe(1);
    h.clock.advance(3);
    await h.getLicense(paymentIntentId, clientSecret);
    expect(lookups()).toBe(2);
  });

  it('stays pending (not 500) when Stripe is unreachable', async () => {
    const h = await harness();
    const { paymentIntentId, clientSecret } = await h.checkout();
    h.stripe.failures.push(500, 500, 500);
    const res = await h.getLicense(paymentIntentId, clientSecret);
    expect(await res.json()).toEqual({ status: 'pending' });
  });

  it('never asks Stripe in mock mode (stripe-mock is stateless)', async () => {
    const h = await harness({ STRIPE_MODE: 'mock', STRIPE_API_BASE: 'http://stripe-mock.test', STRIPE_PUBLISHABLE_KEY: undefined });
    const { paymentIntentId, clientSecret } = await h.checkout();
    await h.getLicense(paymentIntentId, clientSecret);
    expect(h.stripe.requests.filter((r) => r.method === 'GET')).toHaveLength(0);
  });
});

describe('POST /v1/recover', () => {
  async function purchase(h: Awaited<ReturnType<typeof harness>>, email: string) {
    const { paymentIntentId } = await h.checkout(email);
    await h.deliver(succeed(h, paymentIntentId));
    return (await h.store.getLicense(paymentIntentId))!;
  }

  it('emails every (non-refunded) key for the address', async () => {
    const h = await harness();
    const a = await purchase(h, 'buyer@example.com');
    const b = await purchase(h, 'Buyer@Example.com');
    const refunded = await purchase(h, 'buyer@example.com');
    await h.deliver(chargeRefunded(refunded.paymentIntentId));
    await purchase(h, 'someone-else@example.com');
    h.mailer.sent.length = 0;

    const res = await h.postJson('/v1/recover', { email: ' BUYER@example.com ' });
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ ok: true });
    await h.flush();
    expect(h.mailer.sent).toHaveLength(1);
    const email = h.mailer.sent[0]!;
    expect(email.to).toBe('buyer@example.com');
    expect(email.tag).toBe('recovery');
    expect(email.subject).toBe('Your Sayzap license keys (2)');
    expect(email.text).toContain(a.licenseKey);
    expect(email.text).toContain(b.licenseKey);
    expect(email.text).not.toContain(refunded.licenseKey);
  });

  it('answers 200 { ok: true } and sends nothing when there is no purchase', async () => {
    const h = await harness();
    const res = await h.postJson('/v1/recover', { email: 'nobody@example.com' });
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ ok: true });
    await h.flush();
    expect(h.mailer.sent).toHaveLength(0);
  });

  it('responds before looking anything up (no timing difference between known and unknown addresses)', async () => {
    const h = await harness();
    await purchase(h, 'buyer@example.com');
    h.mailer.sent.length = 0;
    await h.postJson('/v1/recover', { email: 'buyer@example.com' });
    expect(h.mailer.sent).toHaveLength(0); // still queued in waitUntil
    expect(h.tasks).toHaveLength(1);
    await h.flush();
    expect(h.mailer.sent).toHaveLength(1);
  });

  it(`sends at most ${LIMITS.recoverPerEmailPerHour} emails per address per hour, silently`, async () => {
    const h = await harness();
    await purchase(h, 'buyer@example.com');
    h.mailer.sent.length = 0;
    for (let i = 0; i < LIMITS.recoverPerEmailPerHour + 2; i++) {
      const res = await h.postJson('/v1/recover', { email: 'buyer@example.com' }, { ip: `192.0.2.${i}` });
      expect(res.status).toBe(200);
      expect(await res.json()).toEqual({ ok: true });
    }
    await h.flush();
    expect(h.mailer.sent).toHaveLength(LIMITS.recoverPerEmailPerHour);
    h.clock.advance(3600);
    await h.postJson('/v1/recover', { email: 'buyer@example.com' });
    await h.flush();
    expect(h.mailer.sent).toHaveLength(LIMITS.recoverPerEmailPerHour + 1);
  });

  it(`returns 429 after ${LIMITS.recoverPerIpPerHour} requests per IP per hour`, async () => {
    const h = await harness();
    for (let i = 0; i < LIMITS.recoverPerIpPerHour; i++) {
      expect((await h.postJson('/v1/recover', { email: `user${i}@example.com` }, { ip: '203.0.113.50' })).status).toBe(200);
    }
    const limited = await h.postJson('/v1/recover', { email: 'another@example.com' }, { ip: '203.0.113.50' });
    expect(limited.status).toBe(429);
    expect(await limited.json()).toEqual({ error: 'rate_limited' });
    expect((await h.postJson('/v1/recover', { email: 'another@example.com' }, { ip: '203.0.113.51' })).status).toBe(200);
  });

  it('buckets IPv6 clients by /64', async () => {
    const h = await harness();
    for (let i = 0; i < LIMITS.recoverPerIpPerHour; i++) {
      await h.postJson('/v1/recover', { email: `u${i}@example.com` }, { ip: `2001:db8:1:2::${(i + 1).toString(16)}` });
    }
    expect((await h.postJson('/v1/recover', { email: 'x@example.com' }, { ip: '2001:db8:1:2:ffff::1' })).status).toBe(429);
    expect((await h.postJson('/v1/recover', { email: 'x@example.com' }, { ip: '2001:db8:1:3::1' })).status).toBe(200);
  });

  it('rejects malformed requests', async () => {
    const h = await harness();
    expect((await h.postJson('/v1/recover', { email: 'not-an-email' })).status).toBe(400);
    expect((await h.call('/v1/recover', { method: 'POST', body: 'email=a@b.co' })).status).toBe(415);
  });
});

describe('POST /v1/dev/simulate-payment', () => {
  it('is a 404 unless STRIPE_MODE=mock', async () => {
    const h = await harness();
    const { paymentIntentId } = await h.checkout();
    const res = await h.postJson('/v1/dev/simulate-payment', { paymentIntentId });
    expect(res.status).toBe(404);
    expect(await res.json()).toEqual({ error: 'not_found' });
    expect((await h.call('/v1/dev/simulate-payment')).status).toBe(404);
    expect(await h.store.getLicense(paymentIntentId)).toBeNull();
  });

  it('in mock mode, signs a payment_intent.succeeded event and runs it through the webhook', async () => {
    const h = await harness({ STRIPE_MODE: 'mock', STRIPE_API_BASE: 'http://stripe-mock.test', STRIPE_PUBLISHABLE_KEY: undefined, STRIPE_WEBHOOK_SECRET: undefined });
    const { paymentIntentId, clientSecret } = await h.checkout('mock@example.com', 'Mock Buyer');
    const res = await h.postJson('/v1/dev/simulate-payment', { paymentIntentId });
    expect(res.status).toBe(200);
    const body = (await res.json()) as Record<string, unknown>;
    expect(body).toMatchObject({ ok: true, webhookStatus: 200 });
    expect(body.eventId).toMatch(/^evt_/);

    const license = (await (await h.getLicense(paymentIntentId, clientSecret)).json()) as Record<string, any>;
    expect(license).toMatchObject({ status: 'issued', email: 'mock@example.com', test: true });
    expect(h.mailer.sent).toHaveLength(1);
    expect(h.mailer.sent[0]!.text).toContain('Hi Mock Buyer,');
    const decoded = await verifyLicenseKey(license.licenseKey, h.publicKeyHex);
    expect(decoded.issuedAt).toBe((await h.store.getCheckout(paymentIntentId))!.createdAt);
  });

  it('404s for an unknown PaymentIntent and 400s for a bad id', async () => {
    const h = await harness({ STRIPE_MODE: 'mock', STRIPE_API_BASE: 'http://stripe-mock.test', STRIPE_PUBLISHABLE_KEY: undefined });
    expect((await h.postJson('/v1/dev/simulate-payment', { paymentIntentId: 'pi_nope' })).status).toBe(404);
    expect((await h.postJson('/v1/dev/simulate-payment', { paymentIntentId: 'nope' })).status).toBe(400);
  });

  it('mints a unique client secret per PaymentIntent in mock mode (stripe-mock repeats one fixture secret)', async () => {
    const h = await harness({ STRIPE_MODE: 'mock', STRIPE_API_BASE: 'http://stripe-mock.test', STRIPE_PUBLISHABLE_KEY: undefined });
    h.stripe.fixedClientSecret = 'pi_1PgafyB7WZ01zgkWSjxsAJo3_secret_Dm43xiq1k0ywrRRjDoi8y1gkM';
    const a = await h.checkout();
    const b = await h.checkout();
    expect(a.clientSecret.startsWith(`${a.paymentIntentId}_secret_`)).toBe(true);
    expect(b.clientSecret.startsWith(`${b.paymentIntentId}_secret_`)).toBe(true);
    expect(a.clientSecret).not.toBe(b.clientSecret);
    expect((await h.getLicense(a.paymentIntentId, b.clientSecret)).status).toBe(403);
    expect((await h.getLicense(a.paymentIntentId, a.clientSecret)).status).toBe(200);
  });

  it('passes real client secrets through untouched outside mock mode', async () => {
    const h = await harness();
    h.stripe.fixedClientSecret = 'pi_other_secret_fromstripe';
    expect((await h.checkout()).clientSecret).toBe('pi_other_secret_fromstripe');
  });
});

describe('CORS', () => {
  it('echoes an allowed Origin on normal and error responses', async () => {
    const h = await harness();
    const ok = await h.call('/v1/config', { origin: 'http://localhost:4321' });
    expect(ok.headers.get('access-control-allow-origin')).toBe('http://localhost:4321');
    expect(ok.headers.get('vary')).toContain('Origin');
    const err = await h.postJson('/v1/checkout', { email: 'bad' });
    expect(err.headers.get('access-control-allow-origin')).toBe(SITE_ORIGIN);
  });

  it('omits the header for unlisted origins and requests without Origin', async () => {
    const h = await harness();
    const evil = await h.call('/v1/config', { origin: 'https://evil.example' });
    expect(evil.status).toBe(200);
    expect(evil.headers.get('access-control-allow-origin')).toBeNull();
    expect(evil.headers.get('vary')).toContain('Origin');
    const none = await h.call('/v1/config', { origin: null });
    expect(none.headers.get('access-control-allow-origin')).toBeNull();
  });

  it('answers preflights for allowed origins', async () => {
    const h = await harness();
    const res = await h.call('/v1/checkout', {
      method: 'OPTIONS',
      headers: { 'access-control-request-method': 'POST', 'access-control-request-headers': 'content-type' },
    });
    expect(res.status).toBe(204);
    expect(res.headers.get('access-control-allow-origin')).toBe(SITE_ORIGIN);
    expect(res.headers.get('access-control-allow-methods')).toBe('GET, POST, OPTIONS');
    expect(res.headers.get('access-control-allow-headers')).toBe('Content-Type');
    expect(res.headers.get('access-control-max-age')).toBe('86400');

    const denied = await h.call('/v1/checkout', { method: 'OPTIONS', origin: 'https://evil.example' });
    expect(denied.status).toBe(204);
    expect(denied.headers.get('access-control-allow-origin')).toBeNull();
    expect(denied.headers.get('access-control-allow-methods')).toBeNull();
  });
});

describe('routing', () => {
  it('404s unknown paths and 405s wrong methods', async () => {
    const h = await harness();
    const missing = await h.call('/v2/whatever');
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({ error: 'not_found' });
    const wrong = await h.call('/v1/checkout');
    expect(wrong.status).toBe(405);
    expect(wrong.headers.get('allow')).toBe('POST');
    expect((await h.call('/v1/config/')).status).toBe(200);
  });

  it('sets defensive headers on every JSON response', async () => {
    const h = await harness();
    const res = await h.call('/v1/nope');
    expect(res.headers.get('content-type')).toBe('application/json; charset=utf-8');
    expect(res.headers.get('x-content-type-options')).toBe('nosniff');
  });
});
