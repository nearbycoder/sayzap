# Payments and licensing

Sayzap is sold once ($49 launch price, $69 regular) through a custom checkout on the website,
powered by Stripe. A small serverless function creates the payment, listens for Stripe's webhook,
signs a license key and emails it. The app verifies keys offline.

Nothing here is live yet. To go live you need a **Stripe account**, a **host for the service**,
an **email provider**, and the **production signing key** — see the checklist at the end.

```
buyer ─▶ site /buy/ ──POST /v1/checkout──▶ service ──create PaymentIntent──▶ Stripe
              │  Stripe Payment Element confirms the payment in the page ─────▶ │
              ▼                                                                 │ payment_intent.succeeded
         site /success/ ──GET /v1/license (polls)──▶ service ◀──POST /v1/webhook┘ (signature verified)
                                                        │ sign Ed25519 key · store · email it
                                                        ▼
                                  key + "Open in Sayzap" (sayzap://activate?key=…) ─▶ app unlocks offline
```

## Pieces

| Piece | Where | Notes |
| --- | --- | --- |
| Buy page | `site/src/pages/buy.astro`, `site/src/scripts/buy.ts` | Price with the regular price struck through, what's included, refund policy; Stripe Payment Element; a **test-mode banner** whenever the service isn't live |
| Success page | `site/src/pages/success.astro` | Polls for the key, shows it with a copy button and the `sayzap://activate` button |
| Lost key | `site/src/pages/recover.astro` | Emails every key for an address (no account) |
| Service | `service/` | TypeScript; Web APIs only in `src/core`; adapters for Cloudflare Workers (`src/worker.ts`, KV) and Node (`src/node.ts`, JSON file) |
| HTTP contract | [docs/service-api.md](docs/service-api.md) | `GET /v1/config`, `POST /v1/checkout`, `POST /v1/webhook`, `GET /v1/license`, `POST /v1/recover` |
| Key format | [docs/license-format.md](docs/license-format.md) | `SZ1-…`, Ed25519 over `SAYZAP-LICENSE-V1`; test vector in `docs/license-test-vector.json` |
| App side | `crates/sayzap-license`, `crates/sayzap-core/src/licensing.rs` | Offline verify, trial, free allowance, deep link, deactivate/transfer |

The service details (all variables, decisions, rate limits, refunds, the Node container) are in
[service/README.md](service/README.md). This page is the owner's guide.

## Testing without any accounts

Everything runs locally against [stripe-mock](https://github.com/stripe/stripe-mock) (Stripe's
official API mock) with fabricated, correctly signed webhooks:

```sh
cd service
npm ci
npm test            # unit + integration (stripe-mock on 127.0.0.1:4330, started if needed)
npm run e2e         # checkout → PaymentIntent in stripe-mock → signed payment_intent.succeeded
                    #   webhook → key issued → verified by the Rust implementation
npm run e2e:worker  # the same against the real Worker runtime (wrangler dev)
```

Full purchase flow with the site and the app:

```sh
npm run mock                                   # terminal 1 (service/): stripe-mock
cp .env.example .env && npm start              # terminal 2 (service/): service on :4340, mock mode
cd ../site && npm run build && npm run preview # terminal 3: site on http://localhost:4322/sayzap-site/
```

Open `/buy/`, enter an email, click **Pay $49 (mock)** (mock mode simulates the payment), and the success page
shows the key and the **Open in Sayzap** button. A test build of the app (any build without
`SAYZAP_LICENSE_PUBLIC_KEY`) accepts those keys; release builds reject test keys.
`ALLOWED_ORIGINS` in `.env` must include the site's origin (e.g. `http://localhost:4322`).

CI (`.github/workflows/service.yml`) runs the typecheck, the unit and stripe-mock integration
tests, both end-to-end runs and the Worker bundle on every change to the service.

## Choosing a host

The service is one function with a small key-value store. Two ready paths; pick either:

| | Cloudflare Workers | Any Node host (VPS, Fly.io, Render, Railway, Docker) |
| --- | --- | --- |
| Code | `src/worker.ts` + KV namespace | `src/node.ts` (or the bundled `dist/node.mjs`) + JSON file on a persistent disk |
| Deploy | `npx wrangler deploy` | `npm run build:node`, copy `dist/node.mjs`, run `node node.mjs` (Dockerfile in service/README.md) |
| Secrets | `npx wrangler secret put …` | environment variables or `LICENSE_SIGNING_KEY_FILE` |
| Notes | Free tier covers launch traffic | Run one instance (single-file store); needs HTTPS in front |

Other fetch-style runtimes (Deno, Bun, Vercel/Netlify edge functions) can mount
`src/core` directly with their own `LicenseStore`.

## Environment variables

Secrets in **bold**. Full table with defaults: [service/README.md](service/README.md#environment-variables).

| Variable | Purpose |
| --- | --- |
| `STRIPE_MODE` | `mock` (local only), `test`, `live` |
| **`STRIPE_SECRET_KEY`** | `sk_…` or a restricted `rk_…` key with PaymentIntents: Write |
| `STRIPE_PUBLISHABLE_KEY` | `pk_test_…` / `pk_live_…`, sent to the browser |
| **`STRIPE_WEBHOOK_SECRET`** | `whsec_…` of the webhook endpoint |
| `PRICE_AMOUNT` / `PRICE_REGULAR_AMOUNT` / `PRICE_CURRENCY` / `PRICE_LABEL` | `4900` / `6900` / `usd` / `Launch price` |
| **`LICENSE_SIGNING_KEY`** | Ed25519 seed (64 hex) that signs keys |
| `LICENSE_PUBLIC_KEY` | Guard: the service refuses to sign if the seed doesn't match this public key |
| `LICENSE_MAJOR` / `LICENSE_SEATS` | `1` / `3`, written into each key |
| `ALLOWED_ORIGINS` | Site origins for CORS, e.g. `https://nearbycoder.github.io` |
| `SITE_URL` / `DOWNLOAD_URL` / `SUPPORT_EMAIL` / `REFUND_DAYS` | Used in emails and `/v1/config` |
| `MAIL_PROVIDER` / `MAIL_FROM` | `console`, `resend`, `postmark` or `webhook`; a verified sender |
| **`RESEND_API_KEY`** / **`POSTMARK_SERVER_TOKEN`** / `MAIL_WEBHOOK_URL` + **`MAIL_WEBHOOK_SECRET`** | For the chosen mail provider |

The site needs one build-time variable: `PUBLIC_API_BASE=https://<service host>` (set it as the
`PUBLIC_API_BASE` repository variable of the private repo; the Site workflow passes it to the build).

## Stripe setup

Do it all in test mode first, then repeat in live mode (keys, webhook endpoints and secrets are
separate per mode).

1. **API keys** (Developers → API keys). Prefer a restricted key with only PaymentIntents: Write.
2. **Product** (optional, for reporting): "Sayzap 1.x lifetime license", $69, launch price $49.
   The service charges `PRICE_AMOUNT` directly; it doesn't reference catalog prices.
3. **Payment methods** (Settings → Payment methods): whatever you enable appears in the Payment
   Element. Methods with delayed confirmation delay the key email until the payment clears.
   For Apple Pay, register the site's domain under Payment method domains.
4. **Webhook endpoint**: `https://<service host>/v1/webhook`, events `payment_intent.succeeded`
   and `charge.refunded`, snapshot payloads, API version `2026-09-30.endive` or later. Put its
   signing secret in `STRIPE_WEBHOOK_SECRET`. Signatures are verified (HMAC-SHA256 over the raw
   body, 5-minute tolerance, constant-time compare) before anything is processed.
5. **Customer emails**: turn on successful-payment receipts. The license email comes from the
   service.
6. **Try it**: card `4242 4242 4242 4242`, any future date, any CVC. Refund it from the dashboard
   and check the service log for `license_refund_recorded`.

## License signing keys

- **Development/test**: `.dev-secrets/license-test-keypair.json` (git-ignored, generated with
  `cargo run -p sayzap-keygen -- keypair`). Builds without `SAYZAP_LICENSE_PUBLIC_KEY` trust this
  key, and keys issued in Stripe test mode carry a test flag that release builds reject.
- **Production**: generate once, on a trusted offline-capable machine:

  ```sh
  cargo run -q -p sayzap-keygen -- keypair > sayzap-license-prod.json
  ```

  Put `private_seed_hex` in your password manager and in the service's `LICENSE_SIGNING_KEY`
  secret, then delete the file. Put `public_key_hex` in the private repo's Actions variable
  `SAYZAP_LICENSE_PUBLIC_KEY` (CI compiles it into release builds) and in the service's
  `LICENSE_PUBLIC_KEY`. Never commit the seed or paste it into CI logs; whoever holds it can mint
  licenses, and replacing it means shipping an app update with the new public key.
- **Never** sign with the production seed while Stripe is in test mode (test cards are free). The
  service refuses to sign with the dev key in live mode.

## Deploy (one command, once configured)

```sh
cd service && npx wrangler deploy          # Cloudflare Workers
# or: npm run build:node && <copy dist/node.mjs to your host and restart it>
```

Then: set the Stripe webhook URL, set `PUBLIC_API_BASE` for the site and re-run the Site workflow,
check `curl https://<service host>/v1/config`, and buy once in test mode end to end.

## What the owner needs to provide

- [ ] A Stripe account (test mode first), its keys and a webhook endpoint
- [ ] A host for the service (Cloudflare account, or a Node host) — not chosen yet
- [ ] An email provider (Resend, Postmark, or your own webhook) with a verified sender domain
- [ ] The production license keypair (generate as above), stored safely
- [ ] `ALLOWED_ORIGINS`, `SITE_URL`, `SUPPORT_EMAIL` for the real domain
- [ ] Review of the refund policy, terms and privacy policy drafts on the site
