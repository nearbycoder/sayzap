#!/usr/bin/env node
/**
 * Tiny stand-in for the Sayzap license service (docs/service-api.md), for developing and
 * screenshotting the buy / success / recover pages without Stripe or the real service.
 * Zero dependencies. NOT the real service — it never talks to Stripe and issues no real keys.
 *
 *   node scripts/dev-api.mjs                      # http://localhost:4329, mode "mock"
 *   PORT=4329 MODE=mock ISSUE_DELAY_MS=2500 node scripts/dev-api.mjs
 *
 * Then build the site against it:  PUBLIC_API_BASE=http://localhost:4329 npm run build && npm run preview
 *
 * Every purchase returns the shared license-format test vector (docs/license-test-vector.json) —
 * a test key signed with a public, throwaway seed. Emails containing "+slow" never get a key
 * (to exercise the success page's timeout state).
 */
import http from 'node:http';
import { randomBytes, createHash } from 'node:crypto';

const PORT = Number(process.env.PORT || 4329);
const MODE = process.env.MODE || 'mock';
const ISSUE_DELAY_MS = Number(process.env.ISSUE_DELAY_MS ?? 2500);

const TEST_VECTOR_KEY =
  'SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYXVD46EKFAVZGPE3F7AC9380EQV665DFJSDAANN5NEP5677RH8SA1ZY8TV8Q9KDCHV2PZCM64EVSH0Q9GPKJ6KV0038';

/** paymentIntentId → { email, secretHash, paidAt, slow } */
const intents = new Map();
const recoverHits = new Map();

const sha = (s) => createHash('sha256').update(s).digest('hex');
const isEmail = (v) => typeof v === 'string' && /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(v.trim()) && v.length <= 254;

function send(res, status, body, origin) {
  const headers = { 'content-type': 'application/json', 'cache-control': 'no-store' };
  if (origin && /^https?:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(origin)) {
    headers['access-control-allow-origin'] = origin;
    headers['vary'] = 'Origin';
  }
  res.writeHead(status, headers);
  res.end(body === undefined ? '' : JSON.stringify(body));
}

async function readJson(req) {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  try {
    return JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}');
  } catch {
    return {};
  }
}

async function handler(req, res) {
  const origin = req.headers.origin;
  const u = new URL(req.url, `http://localhost:${PORT}`);
  const log = (status) => console.log(`${new Date().toISOString().slice(11, 19)} ${req.method} ${u.pathname} → ${status}`);

  if (req.method === 'OPTIONS') {
    res.writeHead(204, {
      'access-control-allow-origin': origin ?? '*',
      'access-control-allow-methods': 'GET, POST, OPTIONS',
      'access-control-allow-headers': 'content-type, accept',
      'access-control-max-age': '600',
      vary: 'Origin',
    });
    return res.end();
  }

  if (req.method === 'GET' && u.pathname === '/v1/config') {
    log(200);
    return send(
      res,
      200,
      {
        mode: MODE,
        publishableKey: MODE === 'mock' ? null : process.env.STRIPE_PUBLISHABLE_KEY || null,
        price: { amount: 4900, regularAmount: 6900, currency: 'usd', label: 'Launch price' },
        product: 'Sayzap 1.x lifetime license',
        refundDays: 14,
      },
      origin,
    );
  }

  if (req.method === 'POST' && u.pathname === '/v1/checkout') {
    const body = await readJson(req);
    if (!isEmail(body.email)) {
      log(400);
      return send(res, 400, { error: 'invalid_email' }, origin);
    }
    const id = `pi_mock_${randomBytes(8).toString('hex')}`;
    const clientSecret = `${id}_secret_${randomBytes(12).toString('hex')}`;
    intents.set(id, {
      email: body.email.trim().toLowerCase(),
      secretHash: sha(clientSecret),
      paidAt: 0,
      slow: body.email.includes('+slow'),
    });
    log(200);
    return send(res, 200, { paymentIntentId: id, clientSecret, publishableKey: null, amount: 4900, currency: 'usd', mode: MODE }, origin);
  }

  if (req.method === 'POST' && u.pathname === '/v1/dev/simulate-payment') {
    if (MODE !== 'mock') {
      log(404);
      return send(res, 404, { error: 'not_found' }, origin);
    }
    const body = await readJson(req);
    const it = intents.get(body.paymentIntentId);
    if (!it) {
      log(404);
      return send(res, 404, { error: 'unknown_payment_intent' }, origin);
    }
    it.paidAt = Date.now();
    log(200);
    return send(res, 200, { delivered: true }, origin);
  }

  if (req.method === 'GET' && u.pathname === '/v1/license') {
    const it = intents.get(u.searchParams.get('payment_intent') ?? '');
    const secret = u.searchParams.get('client_secret') ?? '';
    if (!it || it.secretHash !== sha(secret)) {
      log(403);
      return send(res, 403, { error: 'forbidden' }, origin);
    }
    const ready = it.paidAt && !it.slow && Date.now() - it.paidAt >= ISSUE_DELAY_MS;
    log(200);
    if (!ready) return send(res, 200, { status: 'pending' }, origin);
    return send(
      res,
      200,
      {
        status: 'issued',
        licenseKey: TEST_VECTOR_KEY,
        deepLink: `sayzap://activate?key=${encodeURIComponent(TEST_VECTOR_KEY)}`,
        email: it.email,
        shortId: 'SZ-0123-4567',
        test: true,
      },
      origin,
    );
  }

  if (req.method === 'POST' && u.pathname === '/v1/recover') {
    const ip = req.socket.remoteAddress ?? '?';
    const hits = (recoverHits.get(ip) ?? []).filter((t) => Date.now() - t < 3600_000);
    hits.push(Date.now());
    recoverHits.set(ip, hits);
    if (hits.length > 20) {
      log(429);
      return send(res, 429, { error: 'rate_limited' }, origin);
    }
    log(200);
    return send(res, 200, { ok: true }, origin);
  }

  log(404);
  send(res, 404, { error: 'not_found' }, origin);
}

// Loopback only (both IPv4 and IPv6, since "localhost" may resolve to either).
let listening = 0;
for (const host of ['127.0.0.1', '::1']) {
  const server = http.createServer((req, res) => void handler(req, res));
  server.on('error', (err) => console.warn(`! could not listen on [${host}]:${PORT} — ${err.code}`));
  server.listen(PORT, host, () => {
    if (listening++ === 0) {
      console.log(`Sayzap dev API (mode: ${MODE}) on http://localhost:${PORT} — mock only, no real payments or keys.`);
    }
  });
}
