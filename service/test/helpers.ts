import { createService, type RequestContext } from '../src/core/app.ts';
import { bytesToHex, randomBytes } from '../src/core/bytes.ts';
import { type Config, loadConfig } from '../src/core/config.ts';
import { silentLogger } from '../src/core/http.ts';
import { publicKeyFromSeed } from '../src/core/license.ts';
import type { Mailer, OutgoingEmail } from '../src/core/mail/mailer.ts';
import { type LicenseStore, MemoryLicenseStore } from '../src/core/store.ts';
import { StripeClient } from '../src/core/stripe.ts';
import { signPayload } from '../src/core/webhook-signature.ts';

export const WEBHOOK_SECRET = 'whsec_test_secret_for_unit_tests';
export const SITE_ORIGIN = 'https://sayzap.example';
export const BASE_URL = 'https://service.test';

/** Unit tests use their own ephemeral signing keys (never the dev or production key). */
export function ephemeralSeedHex(): string {
  return bytesToHex(randomBytes(32));
}

export function testEnv(overrides: Record<string, string | undefined> = {}): Record<string, string | undefined> {
  return {
    STRIPE_MODE: 'test',
    STRIPE_SECRET_KEY: 'sk_test_123',
    STRIPE_PUBLISHABLE_KEY: 'pk_test_123',
    STRIPE_WEBHOOK_SECRET: WEBHOOK_SECRET,
    LICENSE_SIGNING_KEY: ephemeralSeedHex(),
    ALLOWED_ORIGINS: `${SITE_ORIGIN},http://localhost:4321`,
    SITE_URL: 'https://sayzap.example/site',
    ...overrides,
  };
}

export class CaptureMailer implements Mailer {
  readonly provider = 'console' as const;
  readonly sent: OutgoingEmail[] = [];
  /** Number of upcoming sends that should fail. */
  failNext = 0;

  async send(email: OutgoingEmail): Promise<void> {
    if (this.failNext > 0) {
      this.failNext--;
      throw new Error('mail provider unavailable');
    }
    this.sent.push(email);
  }
}

export interface FakePaymentIntent {
  id: string;
  object: 'payment_intent';
  amount: number;
  currency: string;
  client_secret: string;
  status: string;
  livemode: boolean;
  created: number;
  metadata: Record<string, string>;
  receipt_email: string | null;
  description: string | null;
  automatic_payment_methods: { enabled: boolean };
}

export interface RecordedRequest {
  method: string;
  url: URL;
  headers: Headers;
  form: URLSearchParams;
}

/** An in-memory stand-in for api.stripe.com: create/retrieve PaymentIntents, inject failures. */
export class FakeStripeApi {
  readonly intents = new Map<string, FakePaymentIntent>();
  readonly requests: RecordedRequest[] = [];
  /** Queue of HTTP statuses to return instead of handling the next requests. */
  readonly failures: number[] = [];
  /** Error body for the next injected failure. */
  failureBody: unknown = { error: { type: 'api_error', message: 'Something went wrong' } };
  #counter = 0;
  livemode = false;
  /** Emulates stripe-mock, which returns the same fixture client_secret for every PaymentIntent. */
  fixedClientSecret: string | null = null;
  now: () => number;

  constructor(now: () => number) {
    this.now = now;
  }

  fetch = async (input: string | URL | Request, init?: RequestInit): Promise<Response> => {
    const url = new URL(typeof input === 'string' || input instanceof URL ? input : input.url);
    const method = (init?.method ?? 'GET').toUpperCase();
    const headers = new Headers(init?.headers);
    const form = new URLSearchParams(typeof init?.body === 'string' ? init.body : '');
    this.requests.push({ method, url, headers, form });
    const failure = this.failures.shift();
    if (failure !== undefined) return Response.json(this.failureBody, { status: failure });
    if (!headers.get('authorization')?.startsWith('Bearer sk_')) return Response.json({ error: { type: 'invalid_request_error' } }, { status: 401 });

    if (method === 'POST' && url.pathname === '/v1/payment_intents') {
      const id = `pi_fake${++this.#counter}abc`;
      const metadata: Record<string, string> = {};
      for (const [k, v] of form) {
        const m = /^metadata\[(.+)\]$/.exec(k);
        if (m) metadata[m[1]!] = v;
      }
      const pi: FakePaymentIntent = {
        id,
        object: 'payment_intent',
        amount: Number(form.get('amount')),
        currency: form.get('currency') ?? 'usd',
        client_secret: this.fixedClientSecret ?? `${id}_secret_${this.#counter}xyz`,
        status: 'requires_payment_method',
        livemode: this.livemode,
        created: Math.floor(this.now() / 1000),
        metadata,
        receipt_email: form.get('receipt_email'),
        description: form.get('description'),
        automatic_payment_methods: { enabled: form.get('automatic_payment_methods[enabled]') === 'true' },
      };
      this.intents.set(id, pi);
      return Response.json(pi);
    }
    const m = /^\/v1\/payment_intents\/([^/]+)$/.exec(url.pathname);
    if (method === 'GET' && m) {
      const pi = this.intents.get(decodeURIComponent(m[1]!));
      return pi ? Response.json(pi) : Response.json({ error: { type: 'invalid_request_error', code: 'resource_missing' } }, { status: 404 });
    }
    return Response.json({ error: { type: 'invalid_request_error', message: 'Unrecognized request URL' } }, { status: 404 });
  };
}

export class Clock {
  ms: number;
  constructor(iso = '2026-11-30T12:00:00Z') {
    this.ms = Date.parse(iso);
  }
  now = (): number => this.ms;
  seconds(): number {
    return Math.floor(this.ms / 1000);
  }
  advance(seconds: number): void {
    this.ms += seconds * 1000;
  }
}

export interface Harness {
  config: Config;
  store: LicenseStore;
  mailer: CaptureMailer;
  stripe: FakeStripeApi;
  clock: Clock;
  publicKeyHex: string;
  /** Background tasks registered through waitUntil. */
  tasks: Promise<unknown>[];
  call(path: string, init?: RequestInit & { ip?: string; origin?: string | null }): Promise<Response>;
  /** Runs all background work queued so far. */
  flush(): Promise<void>;
  postJson(path: string, body: unknown, opts?: { ip?: string; origin?: string | null }): Promise<Response>;
  /** Delivers a signed Stripe event to /v1/webhook. */
  deliver(event: Record<string, unknown>, opts?: { timestamp?: number; secret?: string }): Promise<Response>;
  checkout(email?: string, name?: string): Promise<{ paymentIntentId: string; clientSecret: string }>;
  getLicense(paymentIntentId: string, clientSecret: string): Promise<Response>;
}

export async function harness(envOverrides: Record<string, string | undefined> = {}): Promise<Harness> {
  const clock = new Clock();
  const config = loadConfig(testEnv(envOverrides));
  const store = new MemoryLicenseStore(clock.now);
  const mailer = new CaptureMailer();
  const stripe = new FakeStripeApi(clock.now);
  const service = createService({
    config,
    store,
    mailer,
    stripe: new StripeClient({ secretKey: config.stripeSecretKey, apiBase: config.stripeApiBase, fetch: stripe.fetch, sleep: async () => {} }),
    log: silentLogger,
    now: clock.now,
  });
  const tasks: Promise<unknown>[] = [];
  const publicKeyHex = bytesToHex(await publicKeyFromSeed(config.licenseSigningKey));

  const call: Harness['call'] = (path, init = {}) => {
    const { ip, origin, ...rest } = init;
    const headers = new Headers(rest.headers);
    if (origin !== null) headers.set('origin', origin ?? SITE_ORIGIN);
    const ctx: RequestContext = { clientIp: ip ?? '203.0.113.7', waitUntil: (p) => tasks.push(p) };
    return service.handle(new Request(`${BASE_URL}${path}`, { ...rest, headers }), ctx);
  };
  const postJson: Harness['postJson'] = (path, body, opts = {}) =>
    call(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), ...opts });

  return {
    config,
    store,
    mailer,
    stripe,
    clock,
    publicKeyHex,
    tasks,
    call,
    postJson,
    async flush() {
      while (tasks.length) await tasks.shift();
    },
    async deliver(event, opts = {}) {
      const payload = JSON.stringify(event);
      const header = await signPayload(opts.secret ?? WEBHOOK_SECRET, payload, opts.timestamp ?? clock.seconds());
      return call('/v1/webhook', { method: 'POST', headers: { 'content-type': 'application/json', 'stripe-signature': header }, body: payload, origin: null });
    },
    async checkout(email = 'buyer@example.com', name) {
      const res = await postJson('/v1/checkout', name === undefined ? { email } : { email, name });
      if (res.status !== 200) throw new Error(`checkout failed: ${res.status} ${await res.text()}`);
      return (await res.json()) as { paymentIntentId: string; clientSecret: string };
    },
    getLicense(paymentIntentId, clientSecret) {
      return call(`/v1/license?payment_intent=${encodeURIComponent(paymentIntentId)}&client_secret=${encodeURIComponent(clientSecret)}`);
    },
  };
}

let eventCounter = 0;

/** A Stripe event envelope, shaped like real deliveries. */
export function stripeEvent(type: string, object: Record<string, unknown>, opts: { livemode?: boolean; created?: number } = {}) {
  return {
    id: `evt_test_${++eventCounter}`,
    object: 'event',
    api_version: '2026-09-30.endive',
    created: opts.created ?? Math.floor(Date.now() / 1000),
    data: { object },
    livemode: opts.livemode ?? false,
    pending_webhooks: 1,
    request: { id: null, idempotency_key: null },
    type,
  };
}

/** Marks a fake PaymentIntent succeeded and returns the `payment_intent.succeeded` event for it. */
export function succeed(h: Harness, paymentIntentId: string, opts: { livemode?: boolean } = {}) {
  const pi = h.stripe.intents.get(paymentIntentId);
  if (!pi) throw new Error(`unknown ${paymentIntentId}`);
  pi.status = 'succeeded';
  return stripeEvent('payment_intent.succeeded', { ...pi }, { livemode: opts.livemode ?? pi.livemode, created: h.clock.seconds() });
}

export function chargeRefunded(paymentIntentId: string, opts: { fully?: boolean; amountRefunded?: number; created?: number } = {}) {
  return stripeEvent(
    'charge.refunded',
    {
      id: 'ch_test_1',
      object: 'charge',
      amount: 4900,
      amount_refunded: opts.amountRefunded ?? 4900,
      refunded: opts.fully ?? true,
      payment_intent: paymentIntentId,
    },
    { created: opts.created },
  );
}
