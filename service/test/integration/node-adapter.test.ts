// The Node adapter over real HTTP (ephemeral port), with stripe-mock and the JSON-file store.

import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, describe, expect, it } from 'vitest';
import { createService, type Service } from '../../src/core/app.ts';
import { loadConfig } from '../../src/core/config.ts';
import { silentLogger } from '../../src/core/http.ts';
import type { LicenseStore } from '../../src/core/store.ts';
import { JsonFileLicenseStore } from '../../src/node/json-file-store.ts';
import { listen, type RunningServer } from '../../src/node/server.ts';
import { CaptureMailer, ephemeralSeedHex } from '../helpers.ts';

const dir = mkdtempSync(join(tmpdir(), 'sayzap-node-adapter-'));
afterAll(() => rmSync(dir, { recursive: true, force: true }));

const seed = ephemeralSeedHex();
const config = loadConfig({
  STRIPE_MODE: 'mock',
  STRIPE_SECRET_KEY: 'sk_test_123',
  STRIPE_WEBHOOK_SECRET: 'whsec_test_node_adapter',
  STRIPE_API_BASE: 'http://127.0.0.1:4330',
  LICENSE_SIGNING_KEY: seed,
  ALLOWED_ORIGINS: 'http://localhost:4321',
});

async function start(store: LicenseStore, opts: { trustProxy?: boolean; maxBodyBytes?: number; service?: Service } = {}): Promise<RunningServer> {
  const service = opts.service ?? createService({ config, store, mailer: new CaptureMailer(), log: silentLogger });
  return listen({ service, port: 0, host: '127.0.0.1', trustProxy: opts.trustProxy, maxBodyBytes: opts.maxBodyBytes, log: silentLogger });
}

async function post(base: string, path: string, body: unknown, headers: Record<string, string> = {}) {
  return fetch(`${base}${path}`, { method: 'POST', headers: { 'content-type': 'application/json', origin: 'http://localhost:4321', ...headers }, body: JSON.stringify(body) });
}

describe('Node adapter', () => {
  it('serves the full purchase flow and keeps licenses across a restart (JSON-file store)', async () => {
    const path = join(dir, 'licenses.json');
    let server = await start(await JsonFileLicenseStore.open(path));
    let licenseKey: string;
    let licensePath: string;
    try {
      const checkout = await post(server.url, '/v1/checkout', { email: 'node@example.com' });
      expect(checkout.status).toBe(200);
      expect(checkout.headers.get('access-control-allow-origin')).toBe('http://localhost:4321');
      const { paymentIntentId, clientSecret } = (await checkout.json()) as Record<string, string>;
      licensePath = `/v1/license?payment_intent=${paymentIntentId}&client_secret=${clientSecret}`;
      expect((await post(server.url, '/v1/dev/simulate-payment', { paymentIntentId })).status).toBe(200);
      const issued = (await (await fetch(`${server.url}${licensePath}`)).json()) as Record<string, string>;
      expect(issued.status).toBe('issued');
      licenseKey = issued.licenseKey!;
    } finally {
      await server.close();
    }

    server = await start(await JsonFileLicenseStore.open(path));
    try {
      const again = (await (await fetch(`${server.url}${licensePath}`)).json()) as Record<string, string>;
      expect(again).toMatchObject({ status: 'issued', licenseKey });
    } finally {
      await server.close();
    }
  });

  it('answers CORS preflights and passes status codes and headers through', async () => {
    const server = await start(await JsonFileLicenseStore.open(join(dir, 'cors.json')));
    try {
      const pre = await fetch(`${server.url}/v1/checkout`, {
        method: 'OPTIONS',
        headers: { origin: 'http://localhost:4321', 'access-control-request-method': 'POST', 'access-control-request-headers': 'content-type' },
      });
      expect(pre.status).toBe(204);
      expect(pre.headers.get('access-control-allow-origin')).toBe('http://localhost:4321');
      expect(pre.headers.get('access-control-allow-methods')).toBe('GET, POST, OPTIONS');
      const missing = await fetch(`${server.url}/nope`);
      expect(missing.status).toBe(404);
      expect(await missing.json()).toEqual({ error: 'not_found' });
    } finally {
      await server.close();
    }
  });

  it('rejects oversized bodies with 413', async () => {
    const server = await start(await JsonFileLicenseStore.open(join(dir, 'big.json')), { maxBodyBytes: 1024 });
    try {
      const res = await post(server.url, '/v1/checkout', { email: 'a@b.co', pad: 'x'.repeat(5000) });
      expect(res.status).toBe(413);
      expect(await res.json()).toEqual({ error: 'payload_too_large' });
    } finally {
      await server.close();
    }
  });

  it('uses the socket address for rate limits, or X-Forwarded-For only with trustProxy', async () => {
    const seen: Array<string | null | undefined> = [];
    const spy: Service = {
      async handle(_request, ctx) {
        seen.push(ctx?.clientIp);
        return new Response('{}', { headers: { 'content-type': 'application/json' } });
      },
    };
    const direct = await start(await JsonFileLicenseStore.open(join(dir, 'ip1.json')), { service: spy });
    const proxied = await start(await JsonFileLicenseStore.open(join(dir, 'ip2.json')), { service: spy, trustProxy: true });
    try {
      await fetch(`${direct.url}/v1/config`, { headers: { 'x-forwarded-for': '198.51.100.9' } });
      await fetch(`${proxied.url}/v1/config`, { headers: { 'x-forwarded-for': '198.51.100.9, 10.0.0.1' } });
      expect(seen[0]).toMatch(/127\.0\.0\.1$/);
      expect(seen[1]).toBe('198.51.100.9');
    } finally {
      await direct.close();
      await proxied.close();
    }
  });

  it('waits for background work (waitUntil) before close() resolves', async () => {
    let finished = false;
    const slow: Service = {
      async handle(_request, ctx) {
        ctx?.waitUntil?.(new Promise<void>((resolve) => setTimeout(() => ((finished = true), resolve()), 200)));
        return new Response(null, { status: 204 });
      },
    };
    const server = await start(await JsonFileLicenseStore.open(join(dir, 'bg.json')), { service: slow });
    expect((await fetch(`${server.url}/x`)).status).toBe(204);
    expect(finished).toBe(false);
    await server.close();
    expect(finished).toBe(true);
  });
});
