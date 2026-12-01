// Cloudflare Workers entry. Bindings and vars come from wrangler.toml; secrets from
// `wrangler secret put`. Licenses live in the KV namespace bound as LICENSES.

import { createService, type Service } from './core/app.ts';
import { CloudflareKvLicenseStore } from './core/cloudflare-kv.ts';
import { ConfigError, loadConfig } from './core/config.ts';
import { json, jsonLogger, withCors } from './core/http.ts';
import { createMailer } from './core/mail/mailer.ts';

export interface Env {
  LICENSES: KVNamespace;
  STRIPE_MODE?: string;
  STRIPE_SECRET_KEY?: string;
  STRIPE_PUBLISHABLE_KEY?: string;
  STRIPE_WEBHOOK_SECRET?: string;
  STRIPE_API_BASE?: string;
  PRICE_AMOUNT?: string;
  PRICE_REGULAR_AMOUNT?: string;
  PRICE_CURRENCY?: string;
  PRICE_LABEL?: string;
  LICENSE_SIGNING_KEY?: string;
  LICENSE_PUBLIC_KEY?: string;
  LICENSE_MAJOR?: string;
  LICENSE_SEATS?: string;
  REFUND_DAYS?: string;
  ALLOWED_ORIGINS?: string;
  SITE_URL?: string;
  DOWNLOAD_URL?: string;
  SUPPORT_EMAIL?: string;
  MAIL_PROVIDER?: string;
  MAIL_FROM?: string;
  RESEND_API_KEY?: string;
  POSTMARK_SERVER_TOKEN?: string;
  POSTMARK_MESSAGE_STREAM?: string;
  MAIL_WEBHOOK_URL?: string;
  MAIL_WEBHOOK_SECRET?: string;
}

let cached: { env: Env; service: Service } | null = null;

function serviceFor(env: Env): Service {
  if (cached?.env === env) return cached.service;
  if (!env.LICENSES) throw new ConfigError(['the LICENSES KV namespace binding is missing (see wrangler.toml)']);
  const config = loadConfig(env as unknown as Record<string, unknown>);
  if (config.stripeMode === 'mock') {
    jsonLogger.warn('mock_mode', { message: 'STRIPE_MODE=mock enables POST /v1/dev/simulate-payment. Never deploy mock mode.' });
  }
  const service = createService({ config, store: new CloudflareKvLicenseStore(env.LICENSES), mailer: createMailer(config.mail) });
  cached = { env, service };
  return service;
}

export default {
  async fetch(request, env, ctx): Promise<Response> {
    let service: Service;
    try {
      service = serviceFor(env);
    } catch (err) {
      if (!(err instanceof ConfigError)) throw err;
      // Problems name variables, never values.
      jsonLogger.error('service_misconfigured', { problems: err.problems });
      const origins = (env.ALLOWED_ORIGINS ?? '').split(',').map((o) => o.trim()).filter(Boolean);
      return withCors(json(500, { error: 'service_misconfigured' }), request.headers.get('origin'), origins);
    }
    return service.handle(request, {
      clientIp: request.headers.get('cf-connecting-ip'),
      waitUntil: (promise) => ctx.waitUntil(promise),
    });
  },
} satisfies ExportedHandler<Env>;
