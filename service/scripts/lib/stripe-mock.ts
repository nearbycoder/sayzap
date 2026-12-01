// Locating, probing, starting and stopping stripe-mock (https://github.com/stripe/stripe-mock).
// This project's ports: HTTP 4330, HTTPS 4331, bound to 127.0.0.1 only.

import { type ChildProcess, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { delimiter, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const SERVICE_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
export const STRIPE_MOCK_HOST = '127.0.0.1';
export const STRIPE_MOCK_HTTP_PORT = 4330;
export const STRIPE_MOCK_HTTPS_PORT = 4331;
export const STRIPE_MOCK_URL = `http://${STRIPE_MOCK_HOST}:${STRIPE_MOCK_HTTP_PORT}`;
export const STRIPE_MOCK_ARGS = [
  '-http-addr',
  `${STRIPE_MOCK_HOST}:${STRIPE_MOCK_HTTP_PORT}`,
  '-https-addr',
  `${STRIPE_MOCK_HOST}:${STRIPE_MOCK_HTTPS_PORT}`,
];

export const INSTALL_HINT =
  'stripe-mock not found. Install it with `brew install stripe/stripe-mock/stripe-mock`, or run ' +
  '`npm run mock:install` to download the official release into service/.bin/, or set STRIPE_MOCK_BIN.';

/** STRIPE_MOCK_BIN, then service/.bin/stripe-mock, then PATH. */
export function findStripeMock(): string | null {
  const exe = process.platform === 'win32' ? 'stripe-mock.exe' : 'stripe-mock';
  const candidates = [
    process.env.STRIPE_MOCK_BIN,
    join(SERVICE_DIR, '.bin', exe),
    ...(process.env.PATH ?? '').split(delimiter).filter(Boolean).map((dir) => join(dir, exe)),
  ];
  return candidates.find((c): c is string => !!c && existsSync(c)) ?? null;
}

/** True when stripe-mock (identified by its Stripe-Mock-Version header) answers at `url`. */
export async function isStripeMockUp(url = STRIPE_MOCK_URL): Promise<boolean> {
  try {
    const res = await fetch(`${url}/v1/payment_intents/pi_probe`, {
      headers: { authorization: 'Bearer sk_test_probe' },
      signal: AbortSignal.timeout(1500),
    });
    await res.arrayBuffer();
    return res.headers.has('stripe-mock-version');
  } catch {
    return false;
  }
}

export function stopChild(child: ChildProcess, timeoutMs = 5000): Promise<void> {
  return new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) return resolve();
    const timer = setTimeout(() => child.kill('SIGKILL'), timeoutMs);
    child.once('exit', () => {
      clearTimeout(timer);
      resolve();
    });
    child.kill('SIGTERM');
  });
}

export interface StripeMockHandle {
  url: string;
  /** False when an already-running stripe-mock was reused (then `stop` leaves it alone). */
  startedByUs: boolean;
  stop(): Promise<void>;
}

/** Reuses a stripe-mock already listening on 4330, or starts one and waits until it answers. */
export async function ensureStripeMock(): Promise<StripeMockHandle> {
  if (await isStripeMockUp()) return { url: STRIPE_MOCK_URL, startedByUs: false, stop: async () => {} };
  const bin = findStripeMock();
  if (!bin) throw new Error(INSTALL_HINT);

  const child = spawn(bin, STRIPE_MOCK_ARGS, { stdio: ['ignore', 'pipe', 'pipe'] });
  let output = '';
  const keep = (chunk: Buffer) => {
    output = (output + chunk.toString()).slice(-4000); // stripe-mock logs every request; keep the tail
  };
  child.stdout?.on('data', keep);
  child.stderr?.on('data', keep);
  let spawnError: Error | null = null;
  child.once('error', (err) => {
    spawnError = err;
  });

  const deadline = Date.now() + 15_000;
  while (Date.now() < deadline) {
    if (spawnError) throw spawnError;
    if (child.exitCode !== null) throw new Error(`stripe-mock exited with code ${child.exitCode}:\n${output}`);
    if (await isStripeMockUp()) return { url: STRIPE_MOCK_URL, startedByUs: true, stop: () => stopChild(child) };
    await new Promise((r) => setTimeout(r, 100));
  }
  await stopChild(child);
  throw new Error(`stripe-mock did not answer on ${STRIPE_MOCK_URL} within 15 s:\n${output}`);
}
