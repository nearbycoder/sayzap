// Cloudflare KV backend (binding `LICENSES`). Typed structurally so the core needs no
// Cloudflare type package; `KVNamespace` from @cloudflare/workers-types satisfies it.
//
// KV is eventually consistent (writes can take ~60 s to reach other locations) and has no
// compare-and-set, so `putIfAbsent` is read-then-write. The service is built for that:
// license keys are deterministic per PaymentIntent, and GET /v1/license can fulfil from Stripe
// directly when the webhook's write hasn't reached the buyer's location yet.

import { KeyValueLicenseStore, type KvBackend } from './store.ts';

export interface KvNamespaceLike {
  get(key: string, type: 'text'): Promise<string | null>;
  put(key: string, value: string, options?: { expirationTtl?: number }): Promise<void>;
  list(options?: { prefix?: string | null; cursor?: string | null; limit?: number }): Promise<{
    keys: { name: string }[];
    list_complete: boolean;
    cursor?: string;
  }>;
}

export class CloudflareKv implements KvBackend {
  readonly #ns: KvNamespaceLike;

  constructor(namespace: KvNamespaceLike) {
    this.#ns = namespace;
  }

  get(key: string): Promise<string | null> {
    return this.#ns.get(key, 'text');
  }

  async put(key: string, value: string, ttlSeconds?: number): Promise<void> {
    await this.#ns.put(key, value, ttlSeconds ? { expirationTtl: Math.max(60, Math.ceil(ttlSeconds)) } : undefined);
  }

  async putIfAbsent(key: string, value: string, ttlSeconds?: number): Promise<string | null> {
    const existing = await this.get(key);
    if (existing !== null) return existing;
    await this.put(key, value, ttlSeconds);
    return null;
  }

  async list(prefix: string): Promise<string[]> {
    const names: string[] = [];
    let cursor: string | undefined;
    for (let page = 0; page < 50; page++) {
      const result = await this.#ns.list({ prefix, cursor: cursor ?? null });
      for (const key of result.keys) names.push(key.name);
      if (result.list_complete || !result.cursor) break;
      cursor = result.cursor;
    }
    return names;
  }
}

/** `LicenseStore` on a Cloudflare KV namespace. */
export class CloudflareKvLicenseStore extends KeyValueLicenseStore {
  constructor(namespace: KvNamespaceLike, now: () => number = Date.now) {
    super(new CloudflareKv(namespace), now);
  }
}
