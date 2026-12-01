// Against the real stripe-mock (127.0.0.1:4330). stripe-mock validates every request against
// Stripe's OpenAPI spec, so these prove our exact request shapes are ones Stripe accepts.

import { describe, expect, it } from 'vitest';
import { createService } from '../../src/core/app.ts';
import { bytesToHex } from '../../src/core/bytes.ts';
import { loadConfig } from '../../src/core/config.ts';
import { silentLogger } from '../../src/core/http.ts';
import { publicKeyFromSeed, verifyLicenseKey } from '../../src/core/license.ts';
import { MemoryLicenseStore } from '../../src/core/store.ts';
import { StripeClient, StripeError } from '../../src/core/stripe.ts';
import { signPayload } from '../../src/core/webhook-signature.ts';
import { CaptureMailer, ephemeralSeedHex, stripeEvent } from '../helpers.ts';

const STRIPE_MOCK = 'http://localhost:4330'; // `localhost` as in docs/service-api.md

describe('StripeClient against stripe-mock', () => {
  const client = new StripeClient({ secretKey: 'sk_test_123', apiBase: STRIPE_MOCK, sleep: async () => {} });

  it('creates a PaymentIntent with exactly the parameters checkout sends', async () => {
    const pi = await client.createPaymentIntent(
      {
        amount: 4900,
        currency: 'usd',
        automatic_payment_methods: { enabled: true },
        receipt_email: 'buyer@example.com',
        description: 'Sayzap 1.x lifetime license',
        metadata: { product: 'sayzap', major: '1', email: 'buyer@example.com', name: 'Ada' },
      },
      `sayzap-checkout-${crypto.randomUUID()}`,
    );
    expect(pi.id).toMatch(/^pi_/);
    expect(pi.object).toBe('payment_intent');
    expect(pi.amount).toBe(4900);
    expect(pi.currency).toBe('usd');
    expect(pi.receipt_email).toBe('buyer@example.com');
    expect(pi.automatic_payment_methods).toEqual(expect.objectContaining({ enabled: true }));
    expect(pi.client_secret).toMatch(/_secret_/);
  });

  it('retrieves a PaymentIntent', async () => {
    const pi = await client.retrievePaymentIntent('pi_123abc');
    expect(pi).toMatchObject({ id: 'pi_123abc', object: 'payment_intent', livemode: false });
  });

  it('surfaces validation errors as StripeError without retrying', async () => {
    const err = (await client
      .request('POST', '/v1/payment_intents', { params: { amount: 4900, currency: 'usd', not_a_real_param: 'x' }, idempotencyKey: 'k1' })
      .catch((e: unknown) => e)) as StripeError;
    expect(err).toBeInstanceOf(StripeError);
    expect(err.status).toBe(400);
    expect(err.type).toBe('invalid_request_error');
    expect(err.requestId).toBe('req_123');
  });

  it('reports authentication failures', async () => {
    const bad = new StripeClient({ secretKey: 'sk_live_not_allowed_by_mock', apiBase: STRIPE_MOCK, maxRetries: 0 });
    const err = await bad.retrievePaymentIntent('pi_1').catch((e) => e);
    expect(err).toBeInstanceOf(StripeError);
    expect(err.status).toBe(401);
  });
});

describe('service in mock mode against stripe-mock', () => {
  async function setup() {
    const config = loadConfig({
      STRIPE_MODE: 'mock',
      STRIPE_SECRET_KEY: 'sk_test_123',
      STRIPE_WEBHOOK_SECRET: 'whsec_test_integration',
      STRIPE_API_BASE: STRIPE_MOCK,
      LICENSE_SIGNING_KEY: ephemeralSeedHex(),
      ALLOWED_ORIGINS: 'http://localhost:4321',
    });
    const mailer = new CaptureMailer();
    const store = new MemoryLicenseStore();
    const service = createService({ config, store, mailer, log: silentLogger });
    const publicKeyHex = bytesToHex(await publicKeyFromSeed(config.licenseSigningKey));
    const call = (path: string, body?: unknown) =>
      service.handle(
        new Request(`http://127.0.0.1:4340${path}`, {
          method: body === undefined ? 'GET' : 'POST',
          headers: { origin: 'http://localhost:4321', ...(body === undefined ? {} : { 'content-type': 'application/json' }) },
          body: body === undefined ? undefined : JSON.stringify(body),
        }),
        { clientIp: '127.0.0.1' },
      );
    return { config, mailer, store, call, publicKeyHex };
  }

  it('checkout → pending → simulate-payment → issued, with a key that verifies', async () => {
    const { call, mailer, publicKeyHex } = await setup();
    const checkout = await call('/v1/checkout', { email: 'Mock.Buyer@Example.com', name: 'Mock Buyer' });
    expect(checkout.status).toBe(200);
    const { paymentIntentId, clientSecret, publishableKey, mode, amount, currency } = (await checkout.json()) as Record<string, any>;
    expect(paymentIntentId).toMatch(/^pi_/);
    expect(clientSecret.startsWith(`${paymentIntentId}_secret_`)).toBe(true);
    expect({ publishableKey, mode, amount, currency }).toEqual({ publishableKey: null, mode: 'mock', amount: 4900, currency: 'usd' });

    const path = `/v1/license?payment_intent=${paymentIntentId}&client_secret=${clientSecret}`;
    expect(await (await call(path)).json()).toEqual({ status: 'pending' });

    const simulated = await call('/v1/dev/simulate-payment', { paymentIntentId });
    expect(simulated.status).toBe(200);
    expect(await simulated.json()).toMatchObject({ ok: true, webhookStatus: 200 });

    const issued = (await (await call(path)).json()) as Record<string, any>;
    expect(issued).toMatchObject({ status: 'issued', email: 'mock.buyer@example.com', test: true });
    expect(issued.deepLink).toBe(`sayzap://activate?key=${issued.licenseKey}`);
    const decoded = await verifyLicenseKey(issued.licenseKey, publicKeyHex);
    expect(decoded).toMatchObject({ email: 'mock.buyer@example.com', test: true, major: 1, seats: 3, shortId: issued.shortId });

    expect(mailer.sent).toHaveLength(1);
    expect(mailer.sent[0]!.text).toContain(issued.licenseKey);
  });

  it('stays idempotent across repeated simulated payments and raw webhook redeliveries', async () => {
    const { call, mailer, store, config } = await setup();
    const { paymentIntentId } = (await (await call('/v1/checkout', { email: 'twice@example.com' })).json()) as Record<string, string>;
    await call('/v1/dev/simulate-payment', { paymentIntentId });
    const first = (await store.getLicense(paymentIntentId!))!.licenseKey;
    await call('/v1/dev/simulate-payment', { paymentIntentId });

    // A hand-built, Stripe-signed redelivery with a different event id.
    const event = stripeEvent('payment_intent.succeeded', {
      id: paymentIntentId,
      object: 'payment_intent',
      livemode: false,
      created: (await store.getCheckout(paymentIntentId!))!.createdAt,
      metadata: { product: 'sayzap', major: '1', email: 'twice@example.com' },
    });
    const payload = JSON.stringify(event);
    const res = await createService({ config, store, mailer, log: silentLogger }).handle(
      new Request('http://127.0.0.1:4340/v1/webhook', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'stripe-signature': await signPayload(config.stripeWebhookSecret, payload) },
        body: payload,
      }),
    );
    expect(res.status).toBe(200);
    expect((await store.getLicense(paymentIntentId!))!.licenseKey).toBe(first);
    expect(mailer.sent).toHaveLength(1);
  });

  it('gives each stripe-mock PaymentIntent its own client secret', async () => {
    const { call } = await setup();
    const a = (await (await call('/v1/checkout', { email: 'a@example.com' })).json()) as Record<string, string>;
    const b = (await (await call('/v1/checkout', { email: 'b@example.com' })).json()) as Record<string, string>;
    expect(a.paymentIntentId).not.toBe(b.paymentIntentId);
    expect(a.clientSecret).not.toBe(b.clientSecret);
    const cross = await call(`/v1/license?payment_intent=${a.paymentIntentId}&client_secret=${b.clientSecret}`);
    expect(cross.status).toBe(403);
  });
});
