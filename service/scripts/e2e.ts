// `npm run e2e`: the whole purchase flow against real processes.
//
//   stripe-mock (4330) + Node adapter (4340, STRIPE_MODE=mock)
//   POST /v1/checkout → POST /v1/dev/simulate-payment → poll GET /v1/license
//   → print the key and deep link → verify it with the Rust implementation (sayzap-keygen).
//
// The signing key is the dev/test keypair in ../.dev-secrets/license-test-keypair.json. The
// service process reads it from that file itself (LICENSE_SIGNING_KEY_FILE); this script only
// reads the public half and never prints or copies the private seed.
//
// `npm run e2e:worker` (`--worker`) runs the same flow against the real Worker in `wrangler dev`
// (workerd + local KV) instead. That mode signs with a throwaway keypair generated for the run,
// because wrangler can only receive the key as a --var.

import { type ChildProcess, execFile, spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { bytesToHex, randomBytes } from '../src/core/bytes.ts';
import { publicKeyFromSeed } from '../src/core/license.ts';
import { ensureStripeMock, SERVICE_DIR, type StripeMockHandle, stopChild } from './lib/stripe-mock.ts';

const WORKER_MODE = process.argv.includes('--worker');
const REPO_DIR = join(SERVICE_DIR, '..');
const KEYPAIR_FILE = join(REPO_DIR, '.dev-secrets', 'license-test-keypair.json');
const SERVICE_PORT = 4340;
const WRANGLER_INSPECTOR_PORT = 4349;
const SERVICE_URL = `http://127.0.0.1:${SERVICE_PORT}`;
const SITE_ORIGIN = 'http://localhost:4321';
const BUYER = 'E2E-Buyer@Example.com';

let step = 0;
const ok = (message: string) => console.log(`  ✓ ${message}`);
const begin = (message: string) => console.log(`${++step}. ${message}`);

class E2EError extends Error {}
function check(condition: unknown, message: string): asserts condition {
  if (!condition) throw new E2EError(message);
}

async function api(method: 'GET' | 'POST', path: string, body?: unknown): Promise<{ status: number; headers: Headers; json: any }> {
  const res = await fetch(`${SERVICE_URL}${path}`, {
    method,
    headers: { origin: SITE_ORIGIN, ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    body: body !== undefined ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(15_000),
  });
  const text = await res.text();
  let json: any = null;
  try {
    json = JSON.parse(text);
  } catch {
    json = text;
  }
  return { status: res.status, headers: res.headers, json };
}

async function portInUse(port: number): Promise<boolean> {
  try {
    await fetch(`http://127.0.0.1:${port}/`, { signal: AbortSignal.timeout(1000) });
    return true;
  } catch (err) {
    const code = (err as { cause?: { code?: string } })?.cause?.code;
    return code !== 'ECONNREFUSED';
  }
}

function runCargoVerify(publicKeyHex: string, key: string): Promise<{ code: number; stdout: string; stderr: string }> {
  return new Promise((resolve) => {
    execFile(
      'cargo',
      ['run', '-q', '-p', 'sayzap-keygen', '--', 'verify', '--pub', publicKeyHex, key],
      { cwd: REPO_DIR, timeout: 600_000, maxBuffer: 10 * 1024 * 1024 },
      (error, stdout, stderr) => resolve({ code: error ? ((error as { code?: number }).code ?? 1) : 0, stdout, stderr }),
    );
  });
}

/** Common settings for both targets (mock mode against stripe-mock, console mailer). */
const SERVICE_VARS: Record<string, string> = {
  STRIPE_MODE: 'mock',
  STRIPE_SECRET_KEY: 'sk_test_123',
  STRIPE_PUBLISHABLE_KEY: 'pk_test_123',
  STRIPE_WEBHOOK_SECRET: 'whsec_test_e2e_local_only',
  STRIPE_API_BASE: 'http://localhost:4330',
  ALLOWED_ORIGINS: SITE_ORIGIN,
  SITE_URL: 'http://localhost:4321',
  MAIL_PROVIDER: 'console',
};

function startNodeAdapter(publicKeyHex: string): ChildProcess {
  return spawn(process.execPath, ['src/node.ts'], {
    cwd: SERVICE_DIR,
    // A minimal, explicit environment: nothing from the caller's shell or a .env leaks in.
    env: {
      PATH: process.env.PATH ?? '',
      HOME: process.env.HOME ?? '',
      ...SERVICE_VARS,
      LICENSE_SIGNING_KEY_FILE: KEYPAIR_FILE,
      LICENSE_PUBLIC_KEY: publicKeyHex,
      STORE_PATH: ':memory:',
      PORT: String(SERVICE_PORT),
      HOST: '127.0.0.1',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

function startWranglerDev(seedHex: string, publicKeyHex: string, stateDir: string): ChildProcess {
  // An empty env file stops wrangler from picking up a developer's .env / .dev.vars.
  const envFile = join(stateDir, 'empty.env');
  writeFileSync(envFile, '');
  const vars = { ...SERVICE_VARS, LICENSE_SIGNING_KEY: seedHex, LICENSE_PUBLIC_KEY: publicKeyHex };
  const args = [
    join(SERVICE_DIR, 'node_modules', 'wrangler', 'bin', 'wrangler.js'),
    'dev',
    '--local',
    '--ip',
    '127.0.0.1',
    '--port',
    String(SERVICE_PORT),
    '--inspector-port',
    String(WRANGLER_INSPECTOR_PORT),
    '--persist-to',
    join(stateDir, 'state'),
    '--env-file',
    envFile,
    '--show-interactive-dev-session=false',
    ...Object.entries(vars).flatMap(([k, v]) => ['--var', `${k}:${v}`]),
  ];
  return spawn(process.execPath, args, {
    cwd: SERVICE_DIR,
    env: { ...process.env, WRANGLER_SEND_METRICS: 'false', NO_COLOR: '1' },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

async function main(): Promise<void> {
  let stripeMock: StripeMockHandle | null = null;
  let server: ChildProcess | null = null;
  let serverOutput = '';
  const stateDir = WORKER_MODE ? mkdtempSync(join(tmpdir(), 'sayzap-e2e-worker-')) : null;
  const cleanup = async () => {
    if (server) await stopChild(server, 8000);
    server = null;
    if (stripeMock) await stripeMock.stop();
    stripeMock = null;
    if (stateDir) rmSync(stateDir, { recursive: true, force: true });
  };
  for (const signal of ['SIGINT', 'SIGTERM'] as const) {
    process.once(signal, () => void cleanup().then(() => process.exit(130)));
  }

  try {
    let publicKeyHex: string;
    let seedHex: string | null = null;
    if (WORKER_MODE) {
      begin('Throwaway keypair for this run (wrangler dev mode)');
      seedHex = bytesToHex(randomBytes(32));
      publicKeyHex = bytesToHex(await publicKeyFromSeed(seedHex));
      ok(`public key ${publicKeyHex}`);
    } else {
      begin('Test keypair');
      check(existsSync(KEYPAIR_FILE), `missing ${KEYPAIR_FILE}`);
      const keypair = JSON.parse(readFileSync(KEYPAIR_FILE, 'utf8')) as { public_key_hex?: unknown; private_seed_hex?: unknown };
      check(typeof keypair.public_key_hex === 'string' && /^[0-9a-f]{64}$/i.test(keypair.public_key_hex), 'public_key_hex missing');
      check(typeof keypair.private_seed_hex === 'string', 'private_seed_hex missing'); // presence only; never printed
      publicKeyHex = keypair.public_key_hex;
      ok(`public key ${publicKeyHex} (private seed stays in the file; the service reads it itself)`);
    }

    begin('stripe-mock on 127.0.0.1:4330');
    stripeMock = await ensureStripeMock();
    ok(stripeMock.startedByUs ? 'started stripe-mock' : 'reusing the stripe-mock already running');

    begin(WORKER_MODE ? `Worker in wrangler dev on ${SERVICE_URL} (STRIPE_MODE=mock, local KV)` : `Node adapter on ${SERVICE_URL} (STRIPE_MODE=mock)`);
    check(!(await portInUse(SERVICE_PORT)), `port ${SERVICE_PORT} is already in use; stop whatever is running there (npm start?) and retry`);
    server = WORKER_MODE ? startWranglerDev(seedHex!, publicKeyHex, stateDir!) : startNodeAdapter(publicKeyHex);
    server.stdout?.on('data', (d: Buffer) => (serverOutput += d.toString()));
    server.stderr?.on('data', (d: Buffer) => (serverOutput += d.toString()));
    const deadline = Date.now() + (WORKER_MODE ? 60_000 : 15_000);
    for (;;) {
      check(server.exitCode === null, `service exited with code ${server.exitCode}`);
      try {
        if ((await api('GET', '/v1/config')).status === 200) break;
      } catch {
        // not listening yet
      }
      check(Date.now() < deadline, 'service did not start in time');
      await new Promise((r) => setTimeout(r, 150));
    }
    ok('service is up');

    begin('GET /v1/config');
    const config = await api('GET', '/v1/config');
    check(config.json.mode === 'mock' && config.json.price?.amount === 4900, `unexpected config: ${JSON.stringify(config.json)}`);
    ok(`mode=${config.json.mode}, price=${config.json.price.amount} ${config.json.price.currency} (regular ${config.json.price.regularAmount}), product="${config.json.product}"`);

    begin('POST /v1/checkout');
    const checkout = await api('POST', '/v1/checkout', { email: BUYER, name: 'E2E Buyer' });
    check(checkout.status === 200, `checkout failed: ${checkout.status} ${JSON.stringify(checkout.json)}`);
    check(checkout.headers.get('access-control-allow-origin') === SITE_ORIGIN, 'CORS origin not echoed');
    const { paymentIntentId, clientSecret } = checkout.json as { paymentIntentId: string; clientSecret: string };
    check(/^pi_/.test(paymentIntentId) && clientSecret.startsWith(`${paymentIntentId}_secret_`), 'bad checkout response');
    ok(`PaymentIntent ${paymentIntentId} created in stripe-mock (CORS echoed ${SITE_ORIGIN})`);

    const licensePath = `/v1/license?payment_intent=${encodeURIComponent(paymentIntentId)}&client_secret=${encodeURIComponent(clientSecret)}`;
    begin('GET /v1/license before paying');
    const before = await api('GET', licensePath);
    check(before.status === 200 && before.json.status === 'pending', `expected pending, got ${JSON.stringify(before.json)}`);
    const wrong = await api('GET', `/v1/license?payment_intent=${paymentIntentId}&client_secret=${paymentIntentId}_secret_wrong`);
    check(wrong.status === 403, `wrong client_secret should be 403, got ${wrong.status}`);
    ok('pending; a wrong client_secret gets 403');

    begin('POST /v1/dev/simulate-payment');
    const simulated = await api('POST', '/v1/dev/simulate-payment', { paymentIntentId });
    check(simulated.status === 200 && simulated.json.ok === true, `simulate failed: ${JSON.stringify(simulated.json)}`);
    ok(`signed payment_intent.succeeded ${simulated.json.eventId} delivered to /v1/webhook (HTTP ${simulated.json.webhookStatus})`);

    begin('Poll GET /v1/license');
    let issued: any = null;
    const pollUntil = Date.now() + 15_000;
    while (!issued) {
      const res = await api('GET', licensePath);
      check(res.status === 200, `poll failed: ${res.status}`);
      if (res.json.status === 'issued') issued = res.json;
      else {
        check(Date.now() < pollUntil, 'license not issued within 15 s');
        await new Promise((r) => setTimeout(r, 250));
      }
    }
    check(issued.email === BUYER.toLowerCase(), 'email not normalized');
    check(issued.deepLink === `sayzap://activate?key=${encodeURIComponent(issued.licenseKey)}`, 'deep link mismatch');
    check(issued.test === true, 'mock purchases must issue test keys');
    ok(`issued ${issued.shortId} for ${issued.email} (test key)`);
    console.log(`\n  License key: ${issued.licenseKey}\n  Deep link:   ${issued.deepLink}\n`);

    begin('Idempotency: deliver the payment again');
    const again = await api('POST', '/v1/dev/simulate-payment', { paymentIntentId });
    check(again.status === 200, `second simulate failed: ${JSON.stringify(again.json)}`);
    const reread = await api('GET', licensePath);
    check(reread.json.licenseKey === issued.licenseKey, 'second delivery changed the key');
    ok('second webhook delivery returned the same key');

    begin('License email (console mailer)');
    // workerd's console output reaches us through wrangler with a little delay.
    for (let i = 0; i < 30 && !serverOutput.includes(issued.deepLink); i++) await new Promise((r) => setTimeout(r, 100));
    const emails = serverOutput.split('[console mailer] license email').length - 1;
    check(emails === 1, `expected exactly 1 license email, saw ${emails}`);
    check(serverOutput.includes(issued.licenseKey) && serverOutput.includes(issued.deepLink), 'email lacks the key or deep link');
    ok('exactly one license email, containing the key and the deep link');

    begin('Verify with the Rust implementation (cargo run -p sayzap-keygen -- verify)');
    const rust = await runCargoVerify(publicKeyHex, issued.licenseKey);
    const line = rust.stdout.trim();
    check(rust.code === 0 && line.startsWith('valid:'), `Rust verifier rejected the key (exit ${rust.code}): ${line || rust.stderr.trim()}`);
    ok(line);

    console.log(`\nE2E PASSED (${WORKER_MODE ? 'Cloudflare Worker via wrangler dev' : 'Node adapter'})`);
  } catch (err) {
    console.error(`\nE2E FAILED: ${err instanceof Error ? err.message : err}`);
    if (serverOutput) console.error(`\n--- service output (tail) ---\n${serverOutput.slice(-6000)}`);
    process.exitCode = 1;
  } finally {
    await cleanup();
  }
}

await main();
