// License storage. `LicenseStore` is the domain interface the handlers use. The bundled
// implementations all sit on a tiny key-value backend (`KvBackend`): in-memory (tests/dev),
// Cloudflare KV (`cloudflare-kv.ts`) and a JSON file (`../node/json-file-store.ts`).
//
// Key layout (also what you'll see in the Cloudflare KV dashboard):
//   checkout:<pi_id>                  CheckoutRecord (written once by POST /v1/checkout)
//   license:<pi_id>                   LicenseRecord  (written once on fulfilment, patched on refund)
//   email:<sha256(email)>:<pi_id>     "1"            index for POST /v1/recover (no raw emails in keys)
//   rl:<bucket>:<window>              counter        rate limits, expire with their window

import { sha256Hex } from './bytes.ts';
import type { StripeMode } from './config.ts';

export interface CheckoutRecord {
  paymentIntentId: string;
  emailNormalized: string;
  name: string | null;
  /** SHA-256 (hex) of the PaymentIntent client secret; GET /v1/license compares against it. */
  clientSecretHash: string;
  amount: number;
  currency: string;
  mode: StripeMode;
  /** Unix seconds. */
  createdAt: number;
}

export interface LicenseRecord {
  /** 16 hex chars (the license_id inside the key). */
  licenseId: string;
  /** `SZ-0123-4567`. */
  shortId: string;
  paymentIntentId: string;
  /** Normalized purchaser email (as encoded in the key). */
  email: string;
  name: string | null;
  licenseKey: string;
  major: number;
  seats: number;
  test: boolean;
  /** `issued_at` inside the key (the PaymentIntent's `created`). Unix seconds. */
  issuedAt: number;
  /** When this record was stored. Unix seconds. */
  createdAt: number;
  /** When the license email was accepted by the mailer, or null if not yet. */
  emailSentAt: number | null;
  /** Mirrors Stripe's `charge.refunded`: true once the charge is fully refunded. */
  refunded: boolean;
  amountRefunded?: number;
  refundChargeId?: string;
  refundUpdatedAt?: number;
}

export interface LicenseStore {
  putCheckout(record: CheckoutRecord): Promise<void>;
  getCheckout(paymentIntentId: string): Promise<CheckoutRecord | null>;
  getLicense(paymentIntentId: string): Promise<LicenseRecord | null>;
  /**
   * Stores `record` unless a license already exists for its PaymentIntent, and returns whichever
   * record is now stored. Atomic for the memory and JSON-file stores; Cloudflare KV is eventually
   * consistent, which is why license ids are derived deterministically (see `deriveLicenseId`):
   * a racing duplicate writes the identical key.
   */
  insertLicense(record: LicenseRecord): Promise<{ record: LicenseRecord; created: boolean }>;
  /** Shallow-merges `patch` into the stored license; returns the updated record (null if none). */
  updateLicense(paymentIntentId: string, patch: Partial<LicenseRecord>): Promise<LicenseRecord | null>;
  findLicensesByEmail(emailNormalized: string): Promise<LicenseRecord[]>;
  /**
   * Fixed-window rate-limit counter: counts one hit on `bucket` in the current window of
   * `windowSeconds` and returns the number of hits so far. Stops writing once `cap` is exceeded.
   */
  hit(bucket: string, windowSeconds: number, cap: number): Promise<number>;
}

/** Minimal key-value primitive the bundled stores are built on. Values are strings. */
export interface KvBackend {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, ttlSeconds?: number): Promise<void>;
  /** Writes only if absent. Returns the existing value, or null when this call wrote it. */
  putIfAbsent(key: string, value: string, ttlSeconds?: number): Promise<string | null>;
  /** All keys starting with `prefix`. */
  list(prefix: string): Promise<string[]>;
}

export class KeyValueLicenseStore implements LicenseStore {
  readonly kv: KvBackend;
  readonly #now: () => number;

  constructor(kv: KvBackend, now: () => number = Date.now) {
    this.kv = kv;
    this.#now = now;
  }

  async putCheckout(record: CheckoutRecord): Promise<void> {
    await this.kv.put(`checkout:${record.paymentIntentId}`, JSON.stringify(record));
  }

  async getCheckout(paymentIntentId: string): Promise<CheckoutRecord | null> {
    return parse<CheckoutRecord>(await this.kv.get(`checkout:${paymentIntentId}`));
  }

  async getLicense(paymentIntentId: string): Promise<LicenseRecord | null> {
    return parse<LicenseRecord>(await this.kv.get(`license:${paymentIntentId}`));
  }

  async insertLicense(record: LicenseRecord): Promise<{ record: LicenseRecord; created: boolean }> {
    const key = `license:${record.paymentIntentId}`;
    const existing = parse<LicenseRecord>(await this.kv.get(key));
    if (existing) return { record: existing, created: false };
    // Index first: it is idempotent, and a crash between the two writes must not leave a license
    // that POST /v1/recover can't find.
    await this.kv.put(`email:${await sha256Hex(record.email)}:${record.paymentIntentId}`, '1');
    const raced = await this.kv.putIfAbsent(key, JSON.stringify(record));
    if (raced !== null) return { record: parse<LicenseRecord>(raced) ?? record, created: false };
    return { record, created: true };
  }

  async updateLicense(paymentIntentId: string, patch: Partial<LicenseRecord>): Promise<LicenseRecord | null> {
    const current = await this.getLicense(paymentIntentId);
    if (!current) return null;
    const updated: LicenseRecord = { ...current, ...patch, paymentIntentId: current.paymentIntentId, licenseKey: current.licenseKey };
    await this.kv.put(`license:${paymentIntentId}`, JSON.stringify(updated));
    return updated;
  }

  async findLicensesByEmail(emailNormalized: string): Promise<LicenseRecord[]> {
    const prefix = `email:${await sha256Hex(emailNormalized)}:`;
    const keys = await this.kv.list(prefix);
    const records = await Promise.all(keys.map((key) => this.getLicense(key.slice(prefix.length))));
    return records
      .filter((r): r is LicenseRecord => r !== null && r.email === emailNormalized)
      .sort((a, b) => a.issuedAt - b.issuedAt);
  }

  async hit(bucket: string, windowSeconds: number, cap: number): Promise<number> {
    const window = Math.floor(this.#now() / 1000 / windowSeconds);
    const key = `rl:${bucket}:${window}`;
    const current = Number((await this.kv.get(key)) ?? '0') || 0;
    if (current > cap) return current + 1; // already over the limit: don't spend a write
    const next = current + 1;
    // Expire a little after the window closes (Cloudflare KV's minimum TTL is 60 s).
    await this.kv.put(key, String(next), windowSeconds + 60);
    return next;
  }
}

function parse<T>(text: string | null): T | null {
  if (text === null) return null;
  try {
    return JSON.parse(text) as T;
  } catch {
    return null;
  }
}

/** In-memory backend with TTLs. Single-threaded JS makes `putIfAbsent` atomic. */
export class MemoryKv implements KvBackend {
  readonly entries = new Map<string, { value: string; expiresAt: number | null }>();
  readonly #now: () => number;

  constructor(now: () => number = Date.now) {
    this.#now = now;
  }

  #live(key: string): string | null {
    const entry = this.entries.get(key);
    if (!entry) return null;
    if (entry.expiresAt !== null && entry.expiresAt <= this.#now()) {
      this.entries.delete(key);
      return null;
    }
    return entry.value;
  }

  async get(key: string): Promise<string | null> {
    return this.#live(key);
  }

  async put(key: string, value: string, ttlSeconds?: number): Promise<void> {
    this.entries.set(key, { value, expiresAt: ttlSeconds ? this.#now() + ttlSeconds * 1000 : null });
  }

  async putIfAbsent(key: string, value: string, ttlSeconds?: number): Promise<string | null> {
    const existing = this.#live(key);
    if (existing !== null) return existing;
    this.entries.set(key, { value, expiresAt: ttlSeconds ? this.#now() + ttlSeconds * 1000 : null });
    return null;
  }

  async list(prefix: string): Promise<string[]> {
    return [...this.entries.keys()].filter((key) => key.startsWith(prefix) && this.#live(key) !== null).sort();
  }
}

/** In-memory `LicenseStore` for tests and throwaway local runs. */
export class MemoryLicenseStore extends KeyValueLicenseStore {
  constructor(now: () => number = Date.now) {
    super(new MemoryKv(now), now);
  }
}
