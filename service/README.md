# Sayzap checkout & license service

Sells Sayzap (one-time purchase) with Stripe PaymentIntents and issues offline-verifiable
Ed25519 license keys. One small serverless function: it runs on **Cloudflare Workers** (KV for
storage) or on **any Node host** (JSON file for storage). The marketing site's buy, success and
recover pages call it; the app never does (activation is offline).

- HTTP contract: [`../docs/service-api.md`](../docs/service-api.md) (implemented exactly; extras are listed under [Decisions](#decisions-and-behaviour-details))
- Key format: [`../docs/license-format.md`](../docs/license-format.md); the signer reproduces
  [`../docs/license-test-vector.json`](../docs/license-test-vector.json) byte for byte

```
 site buy page ──POST /v1/checkout──▶ service ──create PaymentIntent──▶ Stripe
       │                                                                 │
       └── Stripe.js confirms payment ─────────────────────────────────▶│
                                                                         │ payment_intent.succeeded
 site success page ──GET /v1/license (poll)──▶ service ◀──POST /v1/webhook┘
                                                 │ sign key (Ed25519), store, email it
                                                 ▼
                                   buyer: key + sayzap://activate?key=… link
```

## Quick start (local, no Stripe account)

```sh
cd service
npm install
npm test              # unit + integration tests (starts stripe-mock on 4330 if needed)
npm run e2e           # full purchase against stripe-mock + the Node adapter, verified by the Rust tool
```

Run it for the site to talk to:

```sh
npm run mock          # terminal 1: stripe-mock on http://127.0.0.1:4330 (HTTPS 4331)
cp .env.example .env  # mock mode, dev/test signing key read from ../.dev-secrets/
npm start             # terminal 2: service on http://127.0.0.1:4340
```

stripe-mock comes from `brew install stripe/stripe-mock/stripe-mock`, or `npm run mock:install`
(downloads the official v0.206.0 release into `service/.bin/`, SHA-256 pinned), or `STRIPE_MOCK_BIN`.

| Command | What it does |
| --- | --- |
| `npm start` / `npm run dev` | Node adapter on port 4340 (loads `.env`; `dev` restarts on changes). Node ≥ 22.18 runs the TypeScript directly |
| `npm run dev:worker` | The Worker in `wrangler dev` on port 4340 (local KV; values from `.dev.vars`, see `.dev.vars.example`) |
| `npm run mock` | stripe-mock on 127.0.0.1:4330/4331 (extra args pass through, e.g. `-- -strict-version-check`) |
| `npm test` | vitest: `unit` + `integration` projects (`npm run test:unit`, `npm run test:integration`) |
| `npm run e2e` | stripe-mock + Node adapter: checkout → simulated payment → poll → print key → `sayzap-keygen verify` |
| `npm run e2e:worker` | Same flow against the real Worker in `wrangler dev` (throwaway signing key) |
| `npm run typecheck` | `tsc` for Node/tests, and for the Worker against `@cloudflare/workers-types` |
| `npm run build:worker` | `wrangler deploy --dry-run --outdir dist/worker` (bundles offline) |
| `npm run build:node` | Self-contained `dist/node.mjs` for any Node ≥ 20 host (no `node_modules` needed) |
| `npm run deploy` | `wrangler deploy` |

## Architecture

```
src/
  core/                 Web-standard APIs only (fetch, Request/Response, crypto.subtle, TextEncoder)
    app.ts              router + handlers: createService({ config, store, mailer }) → handle(Request)
    config.ts           env parsing/validation (errors name variables, never values)
    license.ts          key format: payload, Ed25519 (via @noble/ed25519), Crockford Base32, deep link
    webhook-signature.ts  Stripe-Signature sign/verify (HMAC-SHA256, constant-time, 300 s tolerance)
    stripe.ts           minimal Stripe REST client (form encoding, pinned API version, retries)
    fulfillment.ts      succeeded PaymentIntent → license record + license email
    store.ts            LicenseStore interface; KeyValueLicenseStore; in-memory store
    cloudflare-kv.ts    LicenseStore on a KV namespace (binding LICENSES)
    mail/mailer.ts      Mailer interface: console, Resend, Postmark, generic webhook
    mail/templates.ts   license and recovery emails (plain text + simple HTML)
    http.ts, bytes.ts, email.ts   helpers
  worker.ts             Cloudflare Workers entry (export default { fetch })
  node.ts, node/        Node entry (node:http bridge, JSON-file store)
scripts/                stripe-mock helpers, e2e, downloader
test/                   unit tests; test/integration/ runs against the real stripe-mock
```

**Purchase flow.** `POST /v1/checkout` validates the email, creates a PaymentIntent (amount
`PRICE_AMOUNT`, `automatic_payment_methods[enabled]=true`, `receipt_email`, description, metadata
`product=sayzap`, `major`, `email`, plus `name` when given; idempotency key per request) and stores
`{ paymentIntentId, emailNormalized, clientSecretHash, createdAt }`. The site confirms the payment
with Stripe.js. Stripe then calls `POST /v1/webhook` with `payment_intent.succeeded`; the service
verifies the signature, signs the license, stores it and emails it. The success page polls
`GET /v1/license`, authenticated by the PaymentIntent's client secret (its SHA-256 is compared).

**One key per PaymentIntent, ever.** Fulfilment first looks for a stored license. Beyond that, the
key is a pure function of the PaymentIntent: `license_id` = first 8 bytes of
HMAC-SHA256(signing seed, `"SAYZAP-LICENSE-ID-V1\0" ‖ pi_id`), `issued_at` = the PaymentIntent's
`created`, email from metadata, test flag from `livemode`; Ed25519 is deterministic. So even two
deliveries racing on an eventually consistent store (Cloudflare KV has no compare-and-set) write
the identical key. A stored `emailSentAt` keeps redeliveries from emailing it twice.

**Success page vs. webhook.** If the success page polls before the webhook has landed (or, on
Cloudflare, before the webhook's KV write reached the buyer's location, which can take ~60 s), the
service asks Stripe for the PaymentIntent (at most every 3 s per PaymentIntent) and, when it has
succeeded, issues the same deterministic key itself. The email is always sent by the webhook.
Not done in mock mode (stripe-mock is stateless).

**Storage.** `LicenseStore` is the interface; the bundled implementations sit on a tiny
key-value backend. Keys: `checkout:<pi>`, `license:<pi>`, `email:<sha256(email)>:<pi>` (index for
recovery; no raw emails in key names), `rl:<bucket>:<window>` (rate-limit counters with TTL; the
bucket is an HMAC of the IP or email under the service secret, so neither can be read back).
Implement `LicenseStore` yourself to use a database.

**Email.** `MAIL_PROVIDER` picks the mailer. Each is one `fetch` call: Resend (`POST /emails`, with
`Idempotency-Key: sayzap-license-<pi>`), Postmark (`POST /email`, open/link tracking off), or
`webhook` (POSTs `{ type: "sayzap.email", tag, from, replyTo, to, subject, text, html,
idempotencyKey }` to `MAIL_WEBHOOK_URL`, signed `X-Sayzap-Signature: t=…,v1=…` like Stripe's
scheme when `MAIL_WEBHOOK_SECRET` is set). `console` prints the email instead (dev, or until a
provider is chosen; the success page still shows the key).

**Security.** Webhooks: HMAC-SHA256 over `"{t}.{raw body}"`, constant-time comparison, any of
several `v1` values accepted (secret rotation), timestamps more than 300 s from now rejected.
Events whose `livemode` doesn't match `STRIPE_MODE` are ignored, as are PaymentIntents without
`metadata.product=sayzap` (so other products on the same Stripe account are untouched). Client
secrets are stored only as SHA-256. JSON POSTs require `content-type: application/json` (forces a
CORS preflight). Secrets never appear in logs or config errors. Logs are JSON lines keyed by
PaymentIntent id and short id, without buyer emails.

## API notes beyond the contract

All errors are JSON `{ "error": "<code>" }`:

| Status | Codes |
| --- | --- |
| 400 | `invalid_email`, `invalid_json`, `invalid_request` (bad/missing query or body fields), `invalid_signature`, `invalid_payload` (webhook) |
| 403 | `forbidden` (`GET /v1/license`: unknown PaymentIntent or wrong client secret) |
| 404 | `not_found`, `unknown_payment_intent` (simulate-payment) |
| 405 / 413 / 415 | `method_not_allowed` (with `Allow`), `payload_too_large`, `unsupported_media_type` |
| 429 | `rate_limited` (recover: 20/IP/hour; checkout: 30/IP/hour) |
| 500 | `internal_error`, `fulfillment_failed` / `email_failed` (webhook; Stripe retries), `service_misconfigured` |
| 502 | `payment_provider_error` (Stripe unreachable or refused) |

- `GET /v1/license` also accepts `payment_intent_client_secret` (the name Stripe appends to the
  `return_url`), so the success page can forward Stripe's query string unchanged.
- `POST /v1/dev/simulate-payment` (mock mode) answers `{ "ok": true, "eventId": "evt_…",
  "webhookStatus": 200 }`.
- `GET /v1/config` is cacheable for 60 s; everything else is `no-store`. IPv6 clients are
  rate-limited per /64.

## Environment variables

Strings everywhere (Workers `[vars]`/secrets, or the process environment).

| Variable | Default | Notes |
| --- | --- | --- |
| `STRIPE_MODE` | (required) | `mock` (stripe-mock, enables simulate-payment), `test`, `live`. Never deploy `mock` |
| `STRIPE_SECRET_KEY` | mock: `sk_test_mock` | **Secret.** `sk_…`/`rk_…` matching the mode (`_test_` for mock/test, `_live_` for live) |
| `STRIPE_PUBLISHABLE_KEY` | mock: none | `pk_test_…`/`pk_live_…`; returned to the browser. Required for test/live |
| `STRIPE_WEBHOOK_SECRET` | mock: `whsec_mock_local_only` | **Secret.** `whsec_…` of the dashboard endpoint |
| `STRIPE_API_BASE` | `https://api.stripe.com` | Required in mock mode (`http://localhost:4330`); must stay default in live |
| `PRICE_AMOUNT` | `4900` | Charged amount, minor units (launch price) |
| `PRICE_REGULAR_AMOUNT` | `6900` | Shown struck through |
| `PRICE_CURRENCY` | `usd` | |
| `PRICE_LABEL` | `Launch price` (or `Price` when not discounted) | `price.label` in `/v1/config` |
| `LICENSE_SIGNING_KEY` | (required) | **Secret.** 64 hex chars, Ed25519 seed |
| `LICENSE_PUBLIC_KEY` | none | Optional guard: refuse to issue keys if the seed's public key differs (set it to the key baked into the app) |
| `LICENSE_MAJOR` / `LICENSE_SEATS` | `1` / `3` | Written into every key |
| `REFUND_DAYS` | `14` | `/v1/config` and email copy (0 drops the refund paragraph) |
| `ALLOWED_ORIGINS` | none | Comma-separated origins for CORS, e.g. `https://nearbycoder.github.io,http://localhost:4321` |
| `SITE_URL` | `https://nearbycoder.github.io/sayzap-site` | Links in emails |
| `DOWNLOAD_URL` | `SITE_URL` + `/#download` | Download link in emails |
| `SUPPORT_EMAIL` | none | Reply-To, and the refund contact in emails (otherwise "reply to this email") |
| `MAIL_PROVIDER` | `console` | `console`, `resend`, `postmark`, `webhook` |
| `MAIL_FROM` | `Sayzap <licenses@example.com>` | Required for resend/postmark: a verified sender |
| `RESEND_API_KEY` | | **Secret.** For `resend` |
| `POSTMARK_SERVER_TOKEN` / `POSTMARK_MESSAGE_STREAM` | / `outbound` | **Secret** token for `postmark` |
| `MAIL_WEBHOOK_URL` / `MAIL_WEBHOOK_SECRET` | | For `webhook`; the secret signs requests |
| `PORT` / `HOST` | `4340` / `127.0.0.1` | Node adapter only (`HOST=0.0.0.0` in containers) |
| `STORE_PATH` | `.data/licenses.json` | Node adapter only; `:memory:` for throwaway runs |
| `TRUST_PROXY` | off | Node adapter only: take the client IP from `CF-Connecting-IP`/`X-Forwarded-For` |
| `LICENSE_SIGNING_KEY_FILE` | | Node adapter only: read the seed from a file (keygen JSON with `private_seed_hex`, or a bare hex line) |

Workers binding: `LICENSES` (KV namespace).

## Stripe dashboard setup (owner, before launch)

Do everything in **test mode** first (dashboard toggle), then repeat in live mode.

1. **API keys** (Developers → API keys): put the publishable key in `wrangler.toml`
   (`STRIPE_PUBLISHABLE_KEY`) and the secret key in `npx wrangler secret put STRIPE_SECRET_KEY`.
   Better: create a **restricted key** with only *PaymentIntents: Write* and use that (`rk_…`).
2. **Product and price, for reference** (Product catalog): product "Sayzap 1.x lifetime license",
   one-time price $69.00 (optionally a $49.00 launch price). The service doesn't reference them:
   each PaymentIntent carries `PRICE_AMOUNT` directly, so to change the price, change
   `PRICE_AMOUNT`/`PRICE_REGULAR_AMOUNT` and redeploy. The catalog entries keep reports tidy.
3. **Payment methods** (Settings → Payment methods): the service uses automatic payment methods,
   so the site's Payment Element offers whatever is enabled here (cards, Apple Pay, Google Pay,
   Link…). Methods with delayed confirmation (bank debits, transfers) mean the key is emailed only
   once the payment clears; turn them off if you want every buyer to get the key instantly. For
   Apple Pay on the web, register the site's domain under Settings → Payment method domains.
4. **Webhook endpoint** (Developers → Webhooks / Event destinations → Add destination):
   - Endpoint URL: `https://<your worker>/v1/webhook`
     (e.g. `https://sayzap-service.<subdomain>.workers.dev/v1/webhook`)
   - Events: `payment_intent.succeeded` and `charge.refunded`
   - Payload: snapshot events (the classic `event.data.object` payload, not "thin" events).
     API version: `2026-09-30.endive` or later (the handler reads only stable fields).
   - Copy the signing secret: `npx wrangler secret put STRIPE_WEBHOOK_SECRET`.
5. **Receipts** (Settings → Customer emails): turn on emails for successful payments; Stripe
   sends its receipt to `receipt_email`. The license email is separate and comes from this service.
6. **Statement descriptor** (Settings → Public details): e.g. `SAYZAP`.
7. **Try it** in test mode: buy on the site with card `4242 4242 4242 4242`, any future expiry, any
   CVC. Refund it in the dashboard and check the logs for `license_refund_recorded`.

**Test vs live keys.** Test and live mode have separate API keys, separate webhook endpoints and
separate signing secrets. Live mode needs `STRIPE_MODE=live`, `pk_live_…`, `sk_live_…`/`rk_live_…`
and the live endpoint's `whsec_…`; mismatched key prefixes are a configuration error. Events from
the other mode are ignored. Keys issued in Stripe test mode carry the test flag.

**Important: test-mode purchases are free** (test cards), so a test-mode deployment must not sign
with the production seed, or anyone could mint keys that release builds accept. While in test
mode use the dev/test seed (`private_seed_hex` in `../.dev-secrets/license-test-keypair.json`,
accepted only by pre-release builds); put the production seed in when switching to live. In live
mode the service refuses to sign with the dev/test key.

## Production license keys

Generate the production keypair once, on a trusted machine:

```sh
cd ..   # repository root
cargo run -q -p sayzap-keygen -- keypair
# { "private_seed_hex": "…64 hex…", "public_key_hex": "…64 hex…" }
```

- **Private seed**: store it in your password manager and as the Worker secret
  `npx wrangler secret put LICENSE_SIGNING_KEY` (paste at the prompt). Never commit it, never put
  it in `wrangler.toml`, `.env` or CI logs. Anyone holding it can mint valid keys; replacing it
  means shipping an app update with a new public key.
- **Public key**: bake it into release builds with the build-time env var
  `SAYZAP_LICENSE_PUBLIC_KEY=<public_key_hex>` (builds without it accept dev/test keys only), and
  set `LICENSE_PUBLIC_KEY = "<public_key_hex>"` in `wrangler.toml` so the service refuses to sign if
  the secret ever doesn't match.

## Deploy to Cloudflare Workers

One-time setup (Cloudflare account and login are the owner's):

```sh
cd service
npm ci
npx wrangler login
npx wrangler kv namespace create LICENSES      # paste the printed id into wrangler.toml
# edit wrangler.toml [vars]: STRIPE_MODE, STRIPE_PUBLISHABLE_KEY, ALLOWED_ORIGINS, SITE_URL,
#   MAIL_PROVIDER, MAIL_FROM, LICENSE_PUBLIC_KEY, …
npx wrangler secret put STRIPE_SECRET_KEY
npx wrangler secret put STRIPE_WEBHOOK_SECRET
npx wrangler secret put LICENSE_SIGNING_KEY
npx wrangler secret put RESEND_API_KEY         # or POSTMARK_SERVER_TOKEN / MAIL_WEBHOOK_URL
```

Then, and for every later release, one command:

```sh
npx wrangler deploy        # = npm run deploy
```

After the first deploy: point the Stripe webhook endpoint at `https://<worker>/v1/webhook`, point
the site at `https://<worker>` as its API base, and check `curl https://<worker>/v1/config`.
A misconfigured Worker answers `500 { "error": "service_misconfigured" }` and logs which variables
are wrong (`npx wrangler tail`).

Notes:
- `wrangler.toml` has no account id; Wrangler uses the logged-in account (`CLOUDFLARE_ACCOUNT_ID`
  if you have several). `npm run build:worker` bundles offline to check the build.
- Workers Free covers launch traffic. KV Free allows 1,000 writes/day (check current limits); a
  purchase costs ~5-7 writes, a recovery request 2. Workers Paid lifts this if you outgrow it.
  A Cloudflare rate-limiting rule on `/v1/*` is a cheap extra shield.
- Want test and live side by side? Add a `[env.staging]` section with its own KV namespace and
  vars, and use `--env staging` for `secret put` and `deploy`.

## Running on another host (Node adapter)

Any host that runs Node and has a persistent disk works (VPS, Fly.io, Render, Railway, a Docker
host). It needs HTTPS in front for live Stripe webhooks.

```sh
# Option A: Node >= 22.18 runs the TypeScript directly
npm ci --omit=dev && node src/node.ts

# Option B: any Node >= 20, no node_modules on the server
npm run build:node && scp dist/node.mjs server:/srv/sayzap/ && ssh server 'node /srv/sayzap/node.mjs'
```

Set the same variables as above plus `HOST=0.0.0.0`, `PORT`, `STORE_PATH` on a persistent volume,
`TRUST_PROXY=1` behind the platform's proxy, and the seed via `LICENSE_SIGNING_KEY` or
`LICENSE_SIGNING_KEY_FILE` (e.g. a mounted Docker secret). Run **one instance**: the JSON-file store
is single-process (implement `LicenseStore` on a database to scale out). SIGTERM drains in-flight
background work. Minimal container:

```dockerfile
FROM node:24-slim
WORKDIR /app
COPY dist/node.mjs .
ENV HOST=0.0.0.0 PORT=4340 STORE_PATH=/data/licenses.json
VOLUME /data
CMD ["node", "node.mjs"]
```

Other fetch-style runtimes (Deno, Bun) can mount the core directly:

```ts
const config = loadConfig(Deno.env.toObject());
const store = new MemoryLicenseStore(); // or your own LicenseStore on a database
const service = createService({ config, store, mailer: createMailer(config.mail) });
Deno.serve((req, info) => service.handle(req, { clientIp: info.remoteAddr.hostname }));
```

## stripe-mock

Integration tests and `npm run e2e` reuse a stripe-mock already listening on 127.0.0.1:4330 (it is
recognized by its `Stripe-Mock-Version` header) or start one and stop it afterwards. Only ports
4330 (HTTP) and 4331 (HTTPS) are used. stripe-mock validates every request against Stripe's OpenAPI
spec (unknown parameters are rejected), which is what makes it a useful check of our request
shapes. The pinned API version `2026-09-30.endive` (`src/core/stripe.ts`) is stripe-mock 0.206.0's
spec version; verify with `npm run mock -- -strict-version-check` and `npm test`.

stripe-mock is stateless: it never "pays" anything, returns the same fixture `client_secret` for
every PaymentIntent and doesn't echo `metadata`. Hence mock mode: the service mints a unique client
secret per PaymentIntent, and `POST /v1/dev/simulate-payment` builds and signs the
`payment_intent.succeeded` event itself and runs it through the real webhook handler.

## Decisions and behaviour details

- **license_id** is derived (HMAC of the PaymentIntent id under the signing seed) rather than drawn
  from a RNG: equally unpredictable without the seed, and it guarantees one key per PaymentIntent
  on eventually consistent storage. **issued_at** is the PaymentIntent's creation time.
- **Refunds**: `refunded` mirrors Stripe's `charge.refunded` (true once *fully* refunded);
  partial refunds record `amountRefunded` only. Bookkeeping only: keys can't be revoked.
- **Recovery** emails every non-refunded key for the address in one email; the lookup and
  sending happen after the response (`waitUntil`), so timing doesn't reveal whether a purchase
  exists. Over 5 requests per address per hour → still `200 { ok: true }`, nothing sent. Over 20
  per IP per hour → `429`. A malformed email → `400 invalid_email`.
- **Email failure** in the webhook → `500`, so Stripe redelivers and only the email is retried
  (the key is already stored and visible on the success page).
- **Checkout** is limited to 30 PaymentIntents per IP per hour (`429 rate_limited`).
- **CORS**: exact origin match; disallowed origins get no `Access-Control-Allow-Origin`.

## Dependencies

Runtime (bundled into the Worker and `dist/node.mjs`):

| Package | Version | License | Use |
| --- | --- | --- | --- |
| `@noble/ed25519` | 3.2.0 | MIT | Ed25519 signing (pure JS, zero dependencies, audited) |

Development only:

| Package | Version | License | Use |
| --- | --- | --- | --- |
| `typescript` | 7.0.2 | Apache-2.0 | type-checking |
| `vitest` | 5.1.0 | MIT | tests |
| `wrangler` | 4.162.0 | MIT OR Apache-2.0 | Workers dev/bundle/deploy |
| `@cloudflare/workers-types` | 5.20261115.1 | MIT OR Apache-2.0 | Worker type-checking |
| `@types/node` | 26.6.6 | MIT | Node type-checking |
| `esbuild` | 0.28.2 | MIT | `build:node` bundle |
| `stripe` | 23.1.0 | MIT | tests only: cross-checks our webhook signatures against Stripe's own library |

External tool: `stripe-mock` 0.206.0 (MIT), a Go binary, not an npm package.

Transitive development tooling includes `lightningcss` (MPL-2.0, via vitest → vite) and `sharp`'s
optional libvips binaries (LGPL-3.0-or-later, via wrangler → miniflare). They are used unmodified
on the developer machine and are not part of either deployed bundle. Everything else in the tree is
MIT, Apache-2.0, ISC, BSD or CC0. Versions were resolved with `npm install --before=2026-11-16`
(releases at least two weeks old).
