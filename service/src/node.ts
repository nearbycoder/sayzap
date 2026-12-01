// Node entry: local development and non-Cloudflare hosts. `npm start` (Node >= 22.18 runs the
// TypeScript directly) or `npm run build:node && node dist/node.mjs` (any Node >= 20).
//
// Extra env vars (Node adapter only): PORT (4340), HOST (127.0.0.1), STORE_PATH
// (.data/licenses.json, or ":memory:"), TRUST_PROXY, LICENSE_SIGNING_KEY_FILE.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createService } from './core/app.ts';
import { ConfigError, loadConfig } from './core/config.ts';
import { createMailer } from './core/mail/mailer.ts';
import { type LicenseStore, MemoryLicenseStore } from './core/store.ts';
import { JsonFileLicenseStore } from './node/json-file-store.ts';
import { listen } from './node/server.ts';

/** Reads a seed from a file: `sayzap-keygen keypair` JSON (`private_seed_hex`) or a bare hex line. */
function readSigningKeyFile(path: string): string {
  const text = readFileSync(path, 'utf8');
  try {
    const parsed = JSON.parse(text) as { private_seed_hex?: unknown };
    if (typeof parsed.private_seed_hex === 'string') return parsed.private_seed_hex;
  } catch {
    // not JSON: fall through to a bare hex line
  }
  const line = text.split(/\r?\n/).map((l) => l.trim()).find((l) => /^[0-9a-fA-F]{64}$/.test(l));
  if (!line) throw new Error(`LICENSE_SIGNING_KEY_FILE: no 64-hex seed (or JSON "private_seed_hex") in ${path}`);
  return line;
}

async function main(): Promise<void> {
  const env: Record<string, string | undefined> = { ...process.env };
  if (!env.LICENSE_SIGNING_KEY && env.LICENSE_SIGNING_KEY_FILE) {
    env.LICENSE_SIGNING_KEY = readSigningKeyFile(env.LICENSE_SIGNING_KEY_FILE);
  }

  let config;
  try {
    config = loadConfig(env);
  } catch (err) {
    if (err instanceof ConfigError) {
      console.error(err.message);
      process.exit(1);
    }
    throw err;
  }

  const storePath = env.STORE_PATH ?? '.data/licenses.json';
  const store: LicenseStore = storePath === ':memory:' ? new MemoryLicenseStore() : await JsonFileLicenseStore.open(resolve(storePath));
  const service = createService({ config, store, mailer: createMailer(config.mail) });
  const running = await listen({
    service,
    port: Number(env.PORT ?? 4340),
    host: env.HOST ?? '127.0.0.1',
    trustProxy: env.TRUST_PROXY === '1' || env.TRUST_PROXY === 'true',
  });

  console.log(
    `sayzap-service listening on ${running.url} ` +
      `(mode=${config.stripeMode}, mail=${config.mail.provider}, store=${storePath === ':memory:' ? 'memory' : resolve(storePath)})`,
  );
  if (config.stripeMode === 'mock') {
    console.log(`STRIPE_MODE=mock: Stripe calls go to ${config.stripeApiBase}; POST /v1/dev/simulate-payment is enabled. Never use mock mode in production.`);
  }

  let stopping = false;
  const stop = (signal: string) => {
    if (stopping) return;
    stopping = true;
    console.log(`${signal}: shutting down`);
    void running.close().then(() => process.exit(0));
  };
  process.once('SIGINT', () => stop('SIGINT'));
  process.once('SIGTERM', () => stop('SIGTERM'));
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : err);
  process.exit(1);
});
