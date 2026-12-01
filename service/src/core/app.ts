// The Sayzap checkout & license service as a single `(Request) => Response` handler.
// Implements docs/service-api.md. Host adapters (src/worker.ts, src/node.ts) only supply the
// config, a LicenseStore, a Mailer, the client IP and `waitUntil`.

import { bytesToHex, fromUtf8, hexToBytes, hmacSha256, randomAlphanumeric, sha256Hex, timingSafeEqual } from './bytes.ts';
import type { Config } from './config.ts';
import { isValidEmail, normalizeEmail } from './email.ts';
import {
  emailContext,
  fulfillPaymentIntent,
  isSayzapPaymentIntent,
  type PaymentIntentLike,
  sendLicenseEmail,
} from './fulfillment.ts';
import { HttpError, errorMessage, ipBucket, json, jsonLogger, type Logger, preflight, readJsonObject, withCors } from './http.ts';
import { activateUrl, deepLink } from './license.ts';
import type { Mailer } from './mail/mailer.ts';
import { recoveryEmail } from './mail/templates.ts';
import type { LicenseRecord, LicenseStore } from './store.ts';
import { type FetchLike, STRIPE_API_VERSION, StripeClient, StripeError } from './stripe.ts';
import { signPayload, verifySignature } from './webhook-signature.ts';

export const LIMITS = {
  /** POST /v1/recover: emails per address per hour (over it: still 200, nothing sent). */
  recoverPerEmailPerHour: 5,
  /** POST /v1/recover: requests per IP per hour (over it: 429). */
  recoverPerIpPerHour: 20,
  /** POST /v1/checkout: PaymentIntents per IP per hour (over it: 429). */
  checkoutPerIpPerHour: 30,
  /** GET /v1/license: minimum gap between Stripe look-ups for one PaymentIntent (per instance). */
  stripePollIntervalMs: 3000,
} as const;

const HOUR = 3600;
const MAX_WEBHOOK_BYTES = 1024 * 1024;

export interface ServiceDeps {
  config: Config;
  store: LicenseStore;
  mailer: Mailer;
  /** Defaults to a client for config.stripeApiBase using `fetch`. */
  stripe?: StripeClient;
  fetch?: FetchLike;
  log?: Logger;
  /** Milliseconds since the epoch (tests pin the clock). */
  now?: () => number;
}

export interface RequestContext {
  /** The caller's IP (Workers: CF-Connecting-IP). Used only for rate limiting. */
  clientIp?: string | null;
  /** Keeps background work alive after the response (Workers `ctx.waitUntil`). */
  waitUntil?: (promise: Promise<unknown>) => void;
}

export interface Service {
  handle(request: Request, ctx?: RequestContext): Promise<Response>;
}

type Json = Record<string, unknown>;

function asObject(value: unknown): Json | null {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Json) : null;
}

function cleanName(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const cleaned = value.replace(/[\p{Cc}\p{Cf}]/gu, ' ').replace(/\s+/g, ' ').trim();
  return cleaned ? [...cleaned].slice(0, 100).join('') : null;
}

/**
 * Rate-limit bucket id: a keyed hash (HMAC under the service's secret, domain-separated), so the
 * stored counter names can't be mapped back to IP addresses or emails, unlike a plain hash of an
 * IPv4 address. Counters are short-lived, so a key rotation only resets them.
 */
async function bucketId(config: Config, value: string): Promise<string> {
  const mac = await hmacSha256(config.licenseSigningKey, `SAYZAP-RATE-LIMIT-V1\u0000${value}`);
  return bytesToHex(mac.subarray(0, 16));
}

function metadataOf(value: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(asObject(value) ?? {})) if (typeof v === 'string') out[k] = v;
  return out;
}

/** Normalizes a webhook/API PaymentIntent object into the fields fulfilment needs. */
function paymentIntentLike(obj: Json): PaymentIntentLike | null {
  if (typeof obj.id !== 'string' || !obj.id.startsWith('pi_')) return null;
  return {
    id: obj.id,
    livemode: obj.livemode === true,
    created: typeof obj.created === 'number' ? obj.created : 0,
    metadata: metadataOf(obj.metadata),
    receipt_email: typeof obj.receipt_email === 'string' ? obj.receipt_email : null,
  };
}

export function createService(deps: ServiceDeps): Service {
  const { config, store, mailer } = deps;
  const log = deps.log ?? jsonLogger;
  const now = deps.now ?? Date.now;
  const nowSeconds = () => Math.floor(now() / 1000);
  const stripe =
    deps.stripe ?? new StripeClient({ secretKey: config.stripeSecretKey, apiBase: config.stripeApiBase, apiVersion: STRIPE_API_VERSION, fetch: deps.fetch });
  const lastStripePoll = new Map<string, number>();

  function background(ctx: RequestContext, label: string, task: () => Promise<void>): void {
    const promise = task().catch((err) => log.error(`${label}_failed`, { message: errorMessage(err) }));
    if (ctx.waitUntil) ctx.waitUntil(promise);
  }

  // --- GET /v1/config ---------------------------------------------------------------------
  function getConfig(): Response {
    return json(
      200,
      {
        mode: config.stripeMode,
        publishableKey: config.stripePublishableKey,
        price: {
          amount: config.price.amount,
          regularAmount: config.price.regularAmount,
          currency: config.price.currency,
          label: config.price.label,
        },
        product: config.productName,
        refundDays: config.refundDays,
      },
      { 'cache-control': 'public, max-age=60' },
    );
  }

  // --- POST /v1/checkout ------------------------------------------------------------------
  async function checkout(request: Request, ctx: RequestContext): Promise<Response> {
    const body = await readJsonObject(request);
    const email = typeof body.email === 'string' ? normalizeEmail(body.email) : '';
    if (!isValidEmail(email)) throw new HttpError(400, 'invalid_email');
    const name = cleanName(body.name);

    const hits = await store.hit(`checkout:ip:${await bucketId(config, `ip:${ipBucket(ctx.clientIp)}`)}`, HOUR, LIMITS.checkoutPerIpPerHour);
    if (hits > LIMITS.checkoutPerIpPerHour) throw new HttpError(429, 'rate_limited');

    let pi;
    try {
      pi = await stripe.createPaymentIntent(
        {
          amount: config.price.amount,
          currency: config.price.currency,
          automatic_payment_methods: { enabled: true },
          receipt_email: email,
          description: config.productName,
          metadata: { product: 'sayzap', major: String(config.licenseMajor), email, ...(name ? { name } : {}) },
        },
        `sayzap-checkout-${crypto.randomUUID()}`,
      );
    } catch (err) {
      if (err instanceof StripeError && err.status === 400 && err.param === 'receipt_email') throw new HttpError(400, 'invalid_email');
      log.error('stripe_create_payment_intent_failed', {
        message: errorMessage(err),
        status: err instanceof StripeError ? err.status : undefined,
        code: err instanceof StripeError ? err.code : undefined,
        requestId: err instanceof StripeError ? err.requestId : undefined,
      });
      throw new HttpError(502, 'payment_provider_error');
    }

    if (typeof pi.id !== 'string' || !/^pi_[A-Za-z0-9]{1,250}$/.test(pi.id)) {
      log.error('stripe_unexpected_payment_intent', { id: String(pi.id).slice(0, 80) });
      throw new HttpError(502, 'payment_provider_error');
    }
    let clientSecret = pi.client_secret;
    // stripe-mock answers every PaymentIntent with the same fixture client_secret. Mint a unique
    // one in mock mode so the success page's client_secret check behaves as in production.
    if (config.stripeMode === 'mock' && !clientSecret?.startsWith(`${pi.id}_secret_`)) {
      clientSecret = `${pi.id}_secret_${randomAlphanumeric(24)}`;
    }
    if (!clientSecret) {
      log.error('stripe_payment_intent_without_client_secret', { paymentIntentId: pi.id });
      throw new HttpError(502, 'payment_provider_error');
    }

    await store.putCheckout({
      paymentIntentId: pi.id,
      emailNormalized: email,
      name,
      clientSecretHash: await sha256Hex(clientSecret),
      amount: pi.amount ?? config.price.amount,
      currency: pi.currency ?? config.price.currency,
      mode: config.stripeMode,
      createdAt: nowSeconds(),
    });
    log.info('checkout_created', { paymentIntentId: pi.id, mode: config.stripeMode });
    return json(200, {
      paymentIntentId: pi.id,
      clientSecret,
      publishableKey: config.stripePublishableKey,
      amount: pi.amount ?? config.price.amount,
      currency: pi.currency ?? config.price.currency,
      mode: config.stripeMode,
    });
  }

  // --- POST /v1/webhook -------------------------------------------------------------------
  async function webhook(request: Request): Promise<Response> {
    if (Number(request.headers.get('content-length') ?? '0') > MAX_WEBHOOK_BYTES) throw new HttpError(413, 'payload_too_large');
    const raw = new Uint8Array(await request.arrayBuffer());
    if (raw.length > MAX_WEBHOOK_BYTES) throw new HttpError(413, 'payload_too_large');

    const check = await verifySignature({
      payload: raw,
      header: request.headers.get('stripe-signature'),
      secret: config.stripeWebhookSecret,
      nowSeconds: nowSeconds(),
    });
    if (!check.ok) {
      log.warn('webhook_signature_rejected', { reason: check.reason });
      return json(400, { error: 'invalid_signature' });
    }

    let event: Json | null = null;
    try {
      event = asObject(JSON.parse(fromUtf8(raw)));
    } catch {
      event = null;
    }
    const object = asObject(asObject(event?.data)?.object);
    if (!event || typeof event.type !== 'string' || !object) return json(400, { error: 'invalid_payload' });

    const eventId = typeof event.id === 'string' ? event.id : null;
    if ((event.livemode === true) !== (config.stripeMode === 'live')) {
      log.warn('webhook_livemode_mismatch', { eventId, type: event.type, mode: config.stripeMode });
      return json(200, { received: true });
    }

    if (event.type === 'payment_intent.succeeded') return paymentSucceeded(object, eventId);
    if (event.type === 'charge.refunded') return chargeRefunded(object, eventId);
    return json(200, { received: true });
  }

  async function paymentSucceeded(object: Json, eventId: string | null): Promise<Response> {
    const pi = paymentIntentLike(object);
    if (!pi) return json(400, { error: 'invalid_payload' });
    if (!isSayzapPaymentIntent(pi)) {
      log.info('webhook_ignored_payment_intent', { eventId, paymentIntentId: pi.id, reason: 'metadata.product is not sayzap' });
      return json(200, { received: true });
    }

    let record: LicenseRecord;
    try {
      const result = await fulfillPaymentIntent({ config, store }, pi, nowSeconds());
      record = result.record;
      if (result.created) log.info('license_issued', { source: 'webhook', eventId, paymentIntentId: pi.id, shortId: record.shortId, test: record.test });
    } catch (err) {
      log.error('license_issue_failed', { eventId, paymentIntentId: pi.id, message: errorMessage(err) });
      return json(500, { error: 'fulfillment_failed' }); // Stripe retries with backoff
    }

    if (record.emailSentAt === null) {
      try {
        await sendLicenseEmail({ config, mailer }, record);
        await store.updateLicense(pi.id, { emailSentAt: nowSeconds() });
        log.info('license_email_sent', { paymentIntentId: pi.id, shortId: record.shortId, provider: mailer.provider });
      } catch (err) {
        // The key is stored (the success page shows it); a 500 makes Stripe redeliver the event,
        // which retries just the email.
        log.error('license_email_failed', { paymentIntentId: pi.id, shortId: record.shortId, provider: mailer.provider, message: errorMessage(err) });
        return json(500, { error: 'email_failed' });
      }
    }
    return json(200, { received: true });
  }

  async function chargeRefunded(charge: Json, eventId: string | null): Promise<Response> {
    const ref = charge.payment_intent;
    const paymentIntentId = typeof ref === 'string' ? ref : typeof asObject(ref)?.id === 'string' ? (asObject(ref)!.id as string) : null;
    if (!paymentIntentId) return json(200, { received: true });
    const updated = await store.updateLicense(paymentIntentId, {
      refunded: charge.refunded === true,
      ...(typeof charge.amount_refunded === 'number' ? { amountRefunded: charge.amount_refunded } : {}),
      ...(typeof charge.id === 'string' ? { refundChargeId: charge.id } : {}),
      refundUpdatedAt: nowSeconds(),
    });
    if (updated) {
      log.info('license_refund_recorded', { eventId, paymentIntentId, shortId: updated.shortId, refunded: updated.refunded, amountRefunded: updated.amountRefunded });
    } else {
      log.warn('refund_without_license', { eventId, paymentIntentId });
    }
    return json(200, { received: true });
  }

  // --- GET /v1/license --------------------------------------------------------------------
  async function getLicense(url: URL): Promise<Response> {
    const paymentIntentId = url.searchParams.get('payment_intent') ?? '';
    // `payment_intent_client_secret` is what Stripe appends to the return_url; accepting it lets
    // the success page forward Stripe's query string as is.
    const clientSecret = url.searchParams.get('client_secret') ?? url.searchParams.get('payment_intent_client_secret') ?? '';
    if (!/^pi_[A-Za-z0-9]{1,250}$/.test(paymentIntentId) || !/^[A-Za-z0-9_]{1,500}$/.test(clientSecret)) {
      throw new HttpError(400, 'invalid_request');
    }
    const checkoutRecord = await store.getCheckout(paymentIntentId);
    const presented = hexToBytes(await sha256Hex(clientSecret));
    if (!checkoutRecord || !timingSafeEqual(presented, hexToBytes(checkoutRecord.clientSecretHash))) {
      throw new HttpError(403, 'forbidden');
    }

    let record = await store.getLicense(paymentIntentId);
    if (!record && config.stripeMode !== 'mock') record = await fulfilFromStripe(paymentIntentId);
    if (!record) return json(200, { status: 'pending' });
    return json(200, {
      status: 'issued',
      licenseKey: record.licenseKey,
      deepLink: deepLink(record.licenseKey),
      email: record.email,
      shortId: record.shortId,
      test: record.test,
    });
  }

  /**
   * The success page can beat the webhook (or, on Cloudflare KV, the webhook's write may not have
   * reached the buyer's location yet). Ask Stripe directly and issue the same deterministic key.
   * The email is still sent by the webhook.
   */
  async function fulfilFromStripe(paymentIntentId: string): Promise<LicenseRecord | null> {
    const t = now();
    if (t - (lastStripePoll.get(paymentIntentId) ?? 0) < LIMITS.stripePollIntervalMs) return null;
    if (lastStripePoll.size > 1000) lastStripePoll.clear();
    lastStripePoll.set(paymentIntentId, t);
    try {
      const pi = await stripe.retrievePaymentIntent(paymentIntentId);
      if (pi.status !== 'succeeded' || pi.livemode !== (config.stripeMode === 'live')) return null;
      const like = paymentIntentLike(pi as unknown as Json);
      if (!like || !isSayzapPaymentIntent(like)) return null;
      const { record, created } = await fulfillPaymentIntent({ config, store }, like, nowSeconds());
      if (created) log.info('license_issued', { source: 'success_page', paymentIntentId, shortId: record.shortId, test: record.test });
      return record;
    } catch (err) {
      log.warn('success_page_fulfilment_failed', { paymentIntentId, message: errorMessage(err) });
      return null;
    }
  }

  // --- POST /v1/recover -------------------------------------------------------------------
  async function recover(request: Request, ctx: RequestContext): Promise<Response> {
    const ipHits = await store.hit(`recover:ip:${await bucketId(config, `ip:${ipBucket(ctx.clientIp)}`)}`, HOUR, LIMITS.recoverPerIpPerHour);
    if (ipHits > LIMITS.recoverPerIpPerHour) throw new HttpError(429, 'rate_limited');
    const body = await readJsonObject(request);
    const email = typeof body.email === 'string' ? normalizeEmail(body.email) : '';
    if (!isValidEmail(email)) throw new HttpError(400, 'invalid_email');

    const emailHits = await store.hit(`recover:email:${await bucketId(config, `email:${email}`)}`, HOUR, LIMITS.recoverPerEmailPerHour);
    if (emailHits > LIMITS.recoverPerEmailPerHour) {
      log.info('recover_email_rate_limited', {});
    } else {
      // Look-up and sending happen after the response, so timing can't reveal whether the
      // address has a purchase.
      background(ctx, 'recover_email', async () => {
        const licenses = (await store.findLicensesByEmail(email)).filter((l) => !l.refunded);
        if (licenses.length === 0) {
          log.info('recover_no_licenses', {});
          return;
        }
        const rendered = recoveryEmail({
          ...emailContext(config),
          email,
          licenses: licenses.map((l) => ({ licenseKey: l.licenseKey, deepLink: deepLink(l.licenseKey), activateUrl: activateUrl(config.siteUrl, l.licenseKey), shortId: l.shortId, issuedAt: l.issuedAt, test: l.test })),
        });
        await mailer.send({ to: email, ...rendered, tag: 'recovery' });
        log.info('recover_email_sent', { licenses: licenses.length, provider: mailer.provider });
      });
    }
    return json(200, { ok: true });
  }

  // --- POST /v1/dev/simulate-payment (STRIPE_MODE=mock only) --------------------------------
  async function simulatePayment(request: Request, url: URL, ctx: RequestContext): Promise<Response> {
    if (config.stripeMode !== 'mock') throw new HttpError(404, 'not_found');
    const body = await readJsonObject(request);
    const paymentIntentId = typeof body.paymentIntentId === 'string' ? body.paymentIntentId : '';
    if (!/^pi_[A-Za-z0-9]{1,250}$/.test(paymentIntentId)) throw new HttpError(400, 'invalid_request');
    const checkoutRecord = await store.getCheckout(paymentIntentId);
    if (!checkoutRecord) throw new HttpError(404, 'unknown_payment_intent');

    // Start from stripe-mock's PaymentIntent shape, then make it the one we created.
    let base: Json = {};
    try {
      base = (await stripe.retrievePaymentIntent(paymentIntentId)) as unknown as Json;
    } catch (err) {
      log.warn('simulate_retrieve_failed', { paymentIntentId, message: errorMessage(err) });
    }
    const created = nowSeconds();
    const paymentIntent: Json = {
      ...base,
      id: paymentIntentId,
      object: 'payment_intent',
      amount: checkoutRecord.amount,
      amount_received: checkoutRecord.amount,
      currency: checkoutRecord.currency,
      status: 'succeeded',
      livemode: false,
      created: checkoutRecord.createdAt,
      description: config.productName,
      receipt_email: checkoutRecord.emailNormalized,
      metadata: {
        product: 'sayzap',
        major: String(config.licenseMajor),
        email: checkoutRecord.emailNormalized,
        ...(checkoutRecord.name ? { name: checkoutRecord.name } : {}),
      },
    };
    const event = {
      id: `evt_${randomAlphanumeric(24)}`,
      object: 'event',
      api_version: STRIPE_API_VERSION,
      created,
      data: { object: paymentIntent },
      livemode: false,
      pending_webhooks: 1,
      request: { id: null, idempotency_key: null },
      type: 'payment_intent.succeeded',
    };
    const payload = JSON.stringify(event);
    const delivery = new Request(new URL('/v1/webhook', url), {
      method: 'POST',
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'stripe-signature': await signPayload(config.stripeWebhookSecret, payload, created),
        'user-agent': 'Stripe/1.0 (+https://stripe.com/docs/webhooks)',
      },
      body: payload,
    });
    const result = await handle(delivery, ctx); // full path, signature verification included
    log.info('simulated_payment', { paymentIntentId, eventId: event.id, webhookStatus: result.status });
    return json(result.ok ? 200 : 502, { ok: result.ok, eventId: event.id, webhookStatus: result.status });
  }

  // --- Router ---------------------------------------------------------------------------
  async function route(request: Request, url: URL, ctx: RequestContext): Promise<Response> {
    const path = url.pathname.replace(/\/+$/, '') || '/';
    const method = request.method.toUpperCase();
    const routes: Record<string, Record<string, () => Promise<Response> | Response>> = {
      '/v1/config': { GET: () => getConfig() },
      '/v1/checkout': { POST: () => checkout(request, ctx) },
      '/v1/webhook': { POST: () => webhook(request) },
      '/v1/license': { GET: () => getLicense(url) },
      '/v1/recover': { POST: () => recover(request, ctx) },
      '/v1/dev/simulate-payment': { POST: () => simulatePayment(request, url, ctx) },
    };
    const entry = Object.hasOwn(routes, path) ? routes[path] : undefined;
    if (!entry) throw new HttpError(404, 'not_found');
    const handler = Object.hasOwn(entry, method) ? entry[method] : undefined;
    if (!handler) {
      if (path === '/v1/dev/simulate-payment' && config.stripeMode !== 'mock') throw new HttpError(404, 'not_found');
      return json(405, { error: 'method_not_allowed' }, { allow: Object.keys(entry).join(', ') });
    }
    return handler();
  }

  async function handle(request: Request, ctx: RequestContext = {}): Promise<Response> {
    const origin = request.headers.get('origin');
    if (request.method.toUpperCase() === 'OPTIONS') return preflight(request, config.allowedOrigins);
    let response: Response;
    try {
      response = await route(request, new URL(request.url), ctx);
    } catch (err) {
      if (err instanceof HttpError) {
        response = json(err.status, { error: err.code });
      } else {
        log.error('unhandled_error', { message: errorMessage(err), path: new URL(request.url).pathname });
        response = json(500, { error: 'internal_error' });
      }
    }
    return withCors(response, origin, config.allowedOrigins);
  }

  return { handle };
}
