// Minimal Stripe REST client over `fetch` (form-encoded requests, pinned API version). Works
// against api.stripe.com and stripe-mock alike; no SDK, no Node built-ins.

/**
 * Pinned Stripe API version. It is the version of the OpenAPI spec bundled with stripe-mock
 * 0.206.0, so the mock validates requests against exactly what we send in production.
 * Webhook payloads follow the version configured on the webhook endpoint in the dashboard;
 * the handlers only read fields that are stable across versions.
 */
export const STRIPE_API_VERSION = '2026-09-30.endive';

export type FormValue = string | number | boolean | null | undefined | FormParams | FormValue[];
export interface FormParams {
  [key: string]: FormValue;
}

/** Stripe-style form encoding: `metadata[product]=sayzap`, `items[0][price]=…`. */
export function formEncode(params: FormParams): string {
  const pairs: string[] = [];
  const encodeKey = (key: string) => encodeURIComponent(key).replace(/%5B/g, '[').replace(/%5D/g, ']');
  const add = (key: string, value: FormValue): void => {
    if (value === undefined || value === null) return;
    if (Array.isArray(value)) value.forEach((item, i) => add(`${key}[${i}]`, item));
    else if (typeof value === 'object') for (const [k, v] of Object.entries(value)) add(`${key}[${k}]`, v);
    else pairs.push(`${encodeKey(key)}=${encodeURIComponent(String(value))}`);
  };
  for (const [key, value] of Object.entries(params)) add(key, value);
  return pairs.join('&');
}

export interface PaymentIntent {
  id: string;
  object: 'payment_intent';
  amount: number;
  amount_received?: number;
  currency: string;
  client_secret: string | null;
  status: string;
  livemode: boolean;
  created: number;
  description?: string | null;
  metadata: Record<string, string>;
  receipt_email: string | null;
  [key: string]: unknown;
}

export class StripeError extends Error {
  /** HTTP status, or 0 when Stripe could not be reached. */
  readonly status: number;
  readonly type: string | null;
  readonly code: string | null;
  readonly param: string | null;
  readonly requestId: string | null;
  constructor(init: { message: string; status: number; type?: string | null; code?: string | null; param?: string | null; requestId?: string | null }) {
    super(init.message);
    this.name = 'StripeError';
    this.status = init.status;
    this.type = init.type ?? null;
    this.code = init.code ?? null;
    this.param = init.param ?? null;
    this.requestId = init.requestId ?? null;
  }
}

export type FetchLike = (input: string | URL | Request, init?: RequestInit) => Promise<Response>;

export interface StripeClientOptions {
  secretKey: string;
  /** `https://api.stripe.com`, or stripe-mock's `http://localhost:4330`. */
  apiBase: string;
  apiVersion?: string;
  fetch?: FetchLike;
  /** Retries for network errors, 409, 429 and 5xx (POSTs only with an idempotency key). Default 2. */
  maxRetries?: number;
  timeoutMs?: number;
  sleep?: (ms: number) => Promise<void>;
}

export class StripeClient {
  readonly apiBase: string;
  readonly apiVersion: string;
  readonly #secretKey: string;
  readonly #fetch: FetchLike;
  readonly #maxRetries: number;
  readonly #timeoutMs: number;
  readonly #sleep: (ms: number) => Promise<void>;

  constructor(options: StripeClientOptions) {
    this.apiBase = options.apiBase.replace(/\/+$/, '');
    this.apiVersion = options.apiVersion ?? STRIPE_API_VERSION;
    this.#secretKey = options.secretKey;
    // Wrap rather than store the global: Workers throw "Illegal invocation" on an unbound fetch.
    this.#fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.#maxRetries = options.maxRetries ?? 2;
    this.#timeoutMs = options.timeoutMs ?? 20_000;
    this.#sleep = options.sleep ?? ((ms) => new Promise((resolve) => setTimeout(resolve, ms)));
  }

  createPaymentIntent(params: FormParams, idempotencyKey: string): Promise<PaymentIntent> {
    return this.request<PaymentIntent>('POST', '/v1/payment_intents', { params, idempotencyKey });
  }

  retrievePaymentIntent(id: string): Promise<PaymentIntent> {
    return this.request<PaymentIntent>('GET', `/v1/payment_intents/${encodeURIComponent(id)}`);
  }

  async request<T>(method: 'GET' | 'POST', path: string, options: { params?: FormParams; idempotencyKey?: string } = {}): Promise<T> {
    const encoded = options.params ? formEncode(options.params) : '';
    const url = method === 'GET' && encoded ? `${this.apiBase}${path}?${encoded}` : `${this.apiBase}${path}`;
    const headers: Record<string, string> = {
      authorization: `Bearer ${this.#secretKey}`,
      'stripe-version': this.apiVersion,
      accept: 'application/json',
      'user-agent': 'sayzap-service/1.0',
    };
    if (method === 'POST') headers['content-type'] = 'application/x-www-form-urlencoded';
    if (options.idempotencyKey) headers['idempotency-key'] = options.idempotencyKey;
    // A POST is only safe to retry when Stripe can de-duplicate it.
    const maxRetries = method === 'POST' && !options.idempotencyKey ? 0 : this.#maxRetries;

    for (let attempt = 0; ; attempt++) {
      let response: Response;
      try {
        response = await this.#fetch(url, {
          method,
          headers,
          body: method === 'POST' ? encoded : undefined,
          signal: AbortSignal.timeout(this.#timeoutMs),
        });
      } catch (cause) {
        if (attempt < maxRetries) {
          await this.#sleep(backoff(attempt));
          continue;
        }
        throw new StripeError({ message: `Could not reach Stripe: ${(cause as Error)?.message ?? cause}`, status: 0, type: 'api_connection_error' });
      }

      const text = await response.text();
      let body: unknown = null;
      try {
        body = text ? JSON.parse(text) : null;
      } catch {
        body = null;
      }
      if (response.ok && body && typeof body === 'object') return body as T;

      const err = (body as { error?: Record<string, unknown> } | null)?.error ?? {};
      const str = (v: unknown) => (typeof v === 'string' ? v : null);
      const error = new StripeError({
        message: str(err.message) ?? `Stripe returned HTTP ${response.status}`,
        status: response.status,
        type: str(err.type),
        code: str(err.code),
        param: str(err.param),
        requestId: response.headers.get('request-id'),
      });
      const hint = response.headers.get('stripe-should-retry');
      const retryable = hint === 'true' || (hint !== 'false' && (response.status === 409 || response.status === 429 || response.status >= 500));
      if (retryable && attempt < maxRetries) {
        await this.#sleep(backoff(attempt));
        continue;
      }
      throw error;
    }
  }
}

function backoff(attempt: number): number {
  return Math.min(4000, 500 * 2 ** attempt) + Math.floor(Math.random() * 250);
}
