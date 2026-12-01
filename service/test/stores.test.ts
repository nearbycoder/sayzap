import { mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, describe, expect, it } from 'vitest';
import { CloudflareKvLicenseStore, type KvNamespaceLike } from '../src/core/cloudflare-kv.ts';
import { type CheckoutRecord, type LicenseRecord, type LicenseStore, MemoryLicenseStore } from '../src/core/store.ts';
import { JsonFileLicenseStore } from '../src/node/json-file-store.ts';
import { Clock } from './helpers.ts';

/** Behaves like a Cloudflare KV namespace: TTLs (min 60 s), paginated list() with cursors. */
class FakeKvNamespace implements KvNamespaceLike {
  readonly data = new Map<string, { value: string; expiresAt: number | null }>();
  readonly puts: Array<{ key: string; expirationTtl?: number }> = [];
  readonly now: () => number;
  readonly pageSize: number;
  constructor(now: () => number, pageSize = 2) {
    this.now = now;
    this.pageSize = pageSize;
  }

  async get(key: string, _type: 'text'): Promise<string | null> {
    const entry = this.data.get(key);
    if (!entry || (entry.expiresAt !== null && entry.expiresAt <= this.now())) return null;
    return entry.value;
  }

  async put(key: string, value: string, options?: { expirationTtl?: number }): Promise<void> {
    if (options?.expirationTtl !== undefined && options.expirationTtl < 60) throw new Error('KV: expirationTtl must be at least 60');
    this.puts.push({ key, expirationTtl: options?.expirationTtl });
    this.data.set(key, { value, expiresAt: options?.expirationTtl ? this.now() + options.expirationTtl * 1000 : null });
  }

  async list(options: { prefix?: string | null; cursor?: string | null } = {}) {
    const names = [...this.data.keys()].filter((k) => k.startsWith(options.prefix ?? '')).sort();
    const start = options.cursor ? Number(options.cursor) : 0;
    const keys = names.slice(start, start + this.pageSize).map((name) => ({ name }));
    const done = start + this.pageSize >= names.length;
    return done ? { keys, list_complete: true } : { keys, list_complete: false, cursor: String(start + this.pageSize) };
  }
}

function checkoutRecord(pi: string, email = 'buyer@example.com'): CheckoutRecord {
  return { paymentIntentId: pi, emailNormalized: email, name: null, clientSecretHash: 'ab'.repeat(32), amount: 4900, currency: 'usd', mode: 'test', createdAt: 1 };
}

function licenseRecord(pi: string, email = 'buyer@example.com', overrides: Partial<LicenseRecord> = {}): LicenseRecord {
  return {
    licenseId: '0123456789abcdef',
    shortId: 'SZ-0123-4567',
    paymentIntentId: pi,
    email,
    name: null,
    licenseKey: `SZ1-KEY-${pi}`,
    major: 1,
    seats: 3,
    test: true,
    issuedAt: 100,
    createdAt: 100,
    emailSentAt: null,
    refunded: false,
    ...overrides,
  };
}

const tmpRoot = mkdtempSync(join(tmpdir(), 'sayzap-store-test-'));
afterAll(() => rmSync(tmpRoot, { recursive: true, force: true }));
let fileCounter = 0;

const implementations: Array<[string, (clock: Clock) => Promise<LicenseStore>]> = [
  ['MemoryLicenseStore', async (clock) => new MemoryLicenseStore(clock.now)],
  ['CloudflareKvLicenseStore', async (clock) => new CloudflareKvLicenseStore(new FakeKvNamespace(clock.now), clock.now)],
  ['JsonFileLicenseStore', async (clock) => JsonFileLicenseStore.open(join(tmpRoot, `store-${++fileCounter}.json`), clock.now)],
];

describe.each(implementations)('%s', (_name, open) => {
  it('stores and reads checkout records', async () => {
    const store = await open(new Clock());
    expect(await store.getCheckout('pi_1')).toBeNull();
    await store.putCheckout(checkoutRecord('pi_1'));
    expect(await store.getCheckout('pi_1')).toEqual(checkoutRecord('pi_1'));
  });

  it('inserts a license once; later inserts return the stored record', async () => {
    const store = await open(new Clock());
    const first = await store.insertLicense(licenseRecord('pi_1'));
    expect(first).toEqual({ record: licenseRecord('pi_1'), created: true });
    const second = await store.insertLicense(licenseRecord('pi_1', 'buyer@example.com', { licenseKey: 'SZ1-DIFFERENT' }));
    expect(second.created).toBe(false);
    expect(second.record.licenseKey).toBe('SZ1-KEY-pi_1');
    expect((await store.getLicense('pi_1'))!.licenseKey).toBe('SZ1-KEY-pi_1');
  });

  it('patches licenses but never their key or PaymentIntent', async () => {
    const store = await open(new Clock());
    expect(await store.updateLicense('pi_missing', { refunded: true })).toBeNull();
    await store.insertLicense(licenseRecord('pi_1'));
    const updated = await store.updateLicense('pi_1', { refunded: true, amountRefunded: 4900, licenseKey: 'hijack', paymentIntentId: 'pi_x' });
    expect(updated).toMatchObject({ refunded: true, amountRefunded: 4900, licenseKey: 'SZ1-KEY-pi_1', paymentIntentId: 'pi_1' });
    expect(await store.getLicense('pi_1')).toEqual(updated);
  });

  it('finds every license for an email (and only those), oldest first', async () => {
    const store = await open(new Clock());
    await store.insertLicense(licenseRecord('pi_b', 'buyer@example.com', { issuedAt: 200 }));
    await store.insertLicense(licenseRecord('pi_a', 'buyer@example.com', { issuedAt: 100 }));
    await store.insertLicense(licenseRecord('pi_c', 'buyer@example.com', { issuedAt: 300 }));
    await store.insertLicense(licenseRecord('pi_d', 'other@example.com'));
    const found = await store.findLicensesByEmail('buyer@example.com');
    expect(found.map((r) => r.paymentIntentId)).toEqual(['pi_a', 'pi_b', 'pi_c']);
    expect(await store.findLicensesByEmail('nobody@example.com')).toEqual([]);
  });

  it('counts rate-limit hits per fixed window, and the window rolls over', async () => {
    const clock = new Clock('2026-11-30T12:00:00Z');
    const store = await open(clock);
    const counts = [];
    for (let i = 0; i < 4; i++) counts.push(await store.hit('recover:ip:1.2.3.4', 3600, 2));
    expect(counts).toEqual([1, 2, 3, 4]);
    expect(await store.hit('recover:ip:5.6.7.8', 3600, 2)).toBe(1);
    clock.advance(3600);
    expect(await store.hit('recover:ip:1.2.3.4', 3600, 2)).toBe(1);
  });

  it('expires rate-limit counters after their window', async () => {
    const clock = new Clock('2026-11-30T12:00:00Z');
    const store = await open(clock);
    await store.hit('b', 3600, 5);
    clock.advance(3600 + 61);
    // Previous window's key is gone; nothing to observe except a fresh count.
    expect(await store.hit('b', 3600, 5)).toBe(1);
  });
});

describe('CloudflareKvLicenseStore specifics', () => {
  it('pages through list() results', async () => {
    const clock = new Clock();
    const kv = new FakeKvNamespace(clock.now, 2);
    const store = new CloudflareKvLicenseStore(kv, clock.now);
    for (let i = 0; i < 7; i++) await store.insertLicense(licenseRecord(`pi_${i}`, 'many@example.com', { issuedAt: i }));
    expect((await store.findLicensesByEmail('many@example.com')).length).toBe(7);
  });

  it('uses KV-legal TTLs and stops writing once a limit is exceeded', async () => {
    const clock = new Clock();
    const kv = new FakeKvNamespace(clock.now);
    const store = new CloudflareKvLicenseStore(kv, clock.now);
    for (let i = 0; i < 10; i++) await store.hit('x', 3600, 3);
    const counterWrites = kv.puts.filter((p) => p.key.startsWith('rl:x:'));
    expect(counterWrites).toHaveLength(4); // 1, 2, 3 and the first over-limit hit; then reads only
    expect(counterWrites.every((p) => p.expirationTtl === 3660)).toBe(true);
  });

  it('keeps raw emails out of key names', async () => {
    const clock = new Clock();
    const kv = new FakeKvNamespace(clock.now);
    const store = new CloudflareKvLicenseStore(kv, clock.now);
    await store.insertLicense(licenseRecord('pi_1', 'secret.person@example.com'));
    expect([...kv.data.keys()].some((k) => k.includes('secret.person'))).toBe(false);
    expect([...kv.data.keys()].sort()).toEqual([expect.stringMatching(/^email:[0-9a-f]{64}:pi_1$/), 'license:pi_1']);
  });
});

describe('JsonFileLicenseStore specifics', () => {
  it('persists across restarts', async () => {
    const path = join(tmpRoot, 'persist.json');
    const clock = new Clock();
    const a = await JsonFileLicenseStore.open(path, clock.now);
    await a.putCheckout(checkoutRecord('pi_1'));
    await a.insertLicense(licenseRecord('pi_1'));
    await a.hit('rl', 3600, 5);
    const b = await JsonFileLicenseStore.open(path, clock.now);
    expect(await b.getCheckout('pi_1')).toEqual(checkoutRecord('pi_1'));
    expect((await b.getLicense('pi_1'))!.licenseKey).toBe('SZ1-KEY-pi_1');
    expect(await b.findLicensesByEmail('buyer@example.com')).toHaveLength(1);
    expect(await b.hit('rl', 3600, 5)).toBe(2);
  });

  it('writes owner-only files and drops expired entries', async () => {
    const path = join(tmpRoot, 'perms.json');
    const clock = new Clock();
    const store = await JsonFileLicenseStore.open(path, clock.now);
    await store.hit('old', 60, 5);
    clock.advance(200);
    await store.putCheckout(checkoutRecord('pi_1'));
    expect(statSync(path).mode & 0o777).toBe(0o600);
    const keys = Object.keys((JSON.parse(readFileSync(path, 'utf8')) as { entries: object }).entries);
    expect(keys).toEqual(['checkout:pi_1']);
  });

  it('serializes concurrent writes without losing any', async () => {
    const path = join(tmpRoot, 'concurrent.json');
    const clock = new Clock();
    const store = await JsonFileLicenseStore.open(path, clock.now);
    await Promise.all(Array.from({ length: 25 }, (_, i) => store.insertLicense(licenseRecord(`pi_${i}`))));
    const reopened = await JsonFileLicenseStore.open(path, clock.now);
    expect(await reopened.findLicensesByEmail('buyer@example.com')).toHaveLength(25);
  });

  it('refuses a file that is not a store', async () => {
    const path = join(tmpRoot, 'bogus.json');
    const { writeFileSync } = await import('node:fs');
    writeFileSync(path, '{"hello":1}');
    await expect(JsonFileLicenseStore.open(path)).rejects.toThrow(/not a sayzap store/);
  });
});
