/**
 * Client for the Sayzap checkout & license service (docs/service-api.md).
 * The base URL is fixed at build time (PUBLIC_API_BASE) — it is never read from the page URL,
 * so a crafted link can't point checkout at someone else's server.
 */
export const API_BASE: string = (import.meta.env.PUBLIC_API_BASE || 'http://localhost:4340').replace(/\/+$/, '');

export type Mode = 'mock' | 'test' | 'live';

export interface ServiceConfig {
  mode: Mode;
  publishableKey: string | null;
  price: { amount: number; regularAmount: number; currency: string; label: string };
  product: string;
  refundDays: number;
}
export interface CheckoutResponse {
  paymentIntentId: string;
  clientSecret: string;
  publishableKey: string | null;
  amount: number;
  currency: string;
  mode: Mode;
}
export type LicenseResponse =
  | { status: 'pending' }
  | { status: 'issued'; licenseKey: string; deepLink: string; email: string; shortId: string; test: boolean };

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
  ) {
    super(code);
  }
}

const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]', '::1']);

/**
 * A page served from a public origin must not call a localhost API (the default when PUBLIC_API_BASE
 * isn't set): it can't work, and browsers may prompt for local-network access. Treat it as "not live".
 */
export function apiUsableHere(): boolean {
  try {
    const api = new URL(API_BASE);
    return !LOCAL_HOSTS.has(api.hostname) || LOCAL_HOSTS.has(location.hostname);
  } catch {
    return false;
  }
}

async function request<T>(path: string, init: { method?: string; body?: unknown; timeoutMs?: number } = {}): Promise<T> {
  if (!apiUsableHere()) throw new ApiError(0, 'not_configured');
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), init.timeoutMs ?? 12000);
  let res: Response;
  try {
    res = await fetch(API_BASE + path, {
      method: init.method ?? 'GET',
      headers: init.body === undefined ? { accept: 'application/json' } : { accept: 'application/json', 'content-type': 'application/json' },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
      signal: ctrl.signal,
      mode: 'cors',
      credentials: 'omit',
      cache: 'no-store',
      referrerPolicy: 'no-referrer',
    });
  } catch {
    throw new ApiError(0, 'network');
  } finally {
    clearTimeout(timer);
  }
  let data: unknown = null;
  try {
    data = await res.json();
  } catch {
    /* empty or non-JSON body */
  }
  if (!res.ok) {
    const code = (data as { error?: string } | null)?.error ?? `http_${res.status}`;
    throw new ApiError(res.status, code);
  }
  return data as T;
}

export const api = {
  config: () => request<ServiceConfig>('/v1/config', { timeoutMs: 8000 }),
  checkout: (email: string) => request<CheckoutResponse>('/v1/checkout', { method: 'POST', body: { email } }),
  license: (paymentIntent: string, clientSecret: string) =>
    request<LicenseResponse>(
      `/v1/license?payment_intent=${encodeURIComponent(paymentIntent)}&client_secret=${encodeURIComponent(clientSecret)}`,
      { timeoutMs: 8000 },
    ),
  recover: (email: string) => request<{ ok: boolean }>('/v1/recover', { method: 'POST', body: { email } }),
  simulatePayment: (paymentIntentId: string) =>
    request<unknown>('/v1/dev/simulate-payment', { method: 'POST', body: { paymentIntentId } }),
};

/** Practical email check (the service validates too). */
export function looksLikeEmail(v: string): boolean {
  return /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(v.trim()) && v.trim().length <= 254;
}
