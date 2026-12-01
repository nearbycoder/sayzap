# Sayzap checkout & license service — API contract (v1)

Host-agnostic serverless function (Cloudflare Workers-compatible: Web `fetch` API, Web Crypto, no
Node built-ins in the core). Lives in `service/`. The marketing site's buy, success and recover
pages call it; the app never does (activation is offline).

All bodies are JSON (`content-type: application/json`) except the Stripe webhook, which must be
read as the raw body for signature verification. CORS: `Access-Control-Allow-Origin` echoes the
request `Origin` when it is listed in `ALLOWED_ORIGINS` (comma-separated), with `OPTIONS` preflight.

## `GET /v1/config`

```json
{
  "mode": "mock" | "test" | "live",
  "publishableKey": "pk_test_…" | null,
  "price": { "amount": 4900, "regularAmount": 6900, "currency": "usd", "label": "Launch price" },
  "product": "Sayzap 1.x lifetime license",
  "refundDays": 14
}
```

## `POST /v1/checkout`

Request: `{ "email": "buyer@example.com", "name": "Optional Name" }`

Validates the email (400 `{ "error": "invalid_email" }`). Creates a Stripe PaymentIntent:
amount `PRICE_AMOUNT`, currency `PRICE_CURRENCY`, `automatic_payment_methods[enabled]=true`,
`receipt_email`, `description` "Sayzap 1.x lifetime license",
`metadata[product]=sayzap`, `metadata[major]=1`, `metadata[email]=<normalized email>`,
with an idempotency key. Stores `{ paymentIntentId, emailNormalized, clientSecretHash, createdAt }`.

Response 200:
```json
{
  "paymentIntentId": "pi_…",
  "clientSecret": "pi_…_secret_…",
  "publishableKey": "pk_test_…" | null,
  "amount": 4900, "currency": "usd",
  "mode": "mock" | "test" | "live"
}
```

## `POST /v1/webhook`

Stripe webhook endpoint. Verifies `Stripe-Signature` (`t=…,v1=…`; HMAC-SHA256 of `"{t}.{raw body}"`
with `STRIPE_WEBHOOK_SECRET`, constant-time compare, 300 s tolerance) → 400 on failure.

- `payment_intent.succeeded`: idempotently issues a license for that PaymentIntent (one key per
  PaymentIntent, ever): random 64-bit `license_id`, `major=LICENSE_MAJOR` (1), `seats=LICENSE_SEATS` (3),
  `test` flag = event `livemode == false`, email from metadata (fallback `receipt_email`), signed
  with `LICENSE_SIGNING_KEY` per `docs/license-format.md`. Stores the record and sends the
  license email through the configured mailer.
- `charge.refunded`: marks the matching license `refunded: true` (bookkeeping only — keys are
  verified offline and can't be revoked remotely; the EULA covers refunds).
- Anything else: 200 `{ "received": true }`.

## `GET /v1/license?payment_intent=pi_…&client_secret=…`

The success page polls this (every ~1.5 s, up to ~60 s) after Stripe redirects back. The
`client_secret` must match the PaymentIntent (compare SHA-256 hashes stored at checkout) → 403 otherwise.

```json
{ "status": "pending" }
{ "status": "issued", "licenseKey": "SZ1-…", "deepLink": "sayzap://activate?key=SZ1-…",
  "email": "buyer@example.com", "shortId": "SZ-0123-4567", "test": true }
```

## `POST /v1/recover`

Request `{ "email": "…" }` → always `200 { "ok": true }` (never reveals whether a purchase exists).
If licenses exist for that email, emails every key. Rate-limited (5 per email per hour, 20 per IP
per hour; 429 `{ "error": "rate_limited" }` only for the IP limit).

## `POST /v1/dev/simulate-payment` (mock mode only)

Only when `STRIPE_MODE=mock` (404 otherwise). Request `{ "paymentIntentId": "pi_…" }`. Builds a
`payment_intent.succeeded` event for that PaymentIntent, signs it with `STRIPE_WEBHOOK_SECRET`
exactly as Stripe does, and delivers it to the service's own webhook handler. Lets the site's
buy page complete a purchase against `stripe-mock`, where Stripe.js can't confirm payments.

## Environment

| Variable | Example | Notes |
| --- | --- | --- |
| `STRIPE_MODE` | `mock` / `test` / `live` | `mock` talks to stripe-mock |
| `STRIPE_SECRET_KEY` | `sk_test_…` | stripe-mock accepts any `sk_test_…` |
| `STRIPE_PUBLISHABLE_KEY` | `pk_test_…` | returned to the browser |
| `STRIPE_WEBHOOK_SECRET` | `whsec_…` | |
| `STRIPE_API_BASE` | `http://localhost:4330` | stripe-mock only |
| `PRICE_AMOUNT` / `PRICE_REGULAR_AMOUNT` / `PRICE_CURRENCY` | `4900` / `6900` / `usd` | launch / regular |
| `LICENSE_SIGNING_KEY` | 64 hex chars | Ed25519 seed. Secret. |
| `LICENSE_MAJOR` / `LICENSE_SEATS` | `1` / `3` | |
| `ALLOWED_ORIGINS` | `https://nearbycoder.github.io,http://localhost:4321` | |
| `SITE_URL` | `https://nearbycoder.github.io/sayzap-site` | links in emails |
| `MAIL_PROVIDER` | `console` / `resend` / `postmark` / `webhook` | pluggable |
| `MAIL_FROM` | `Sayzap <licenses@example.com>` | |
| `RESEND_API_KEY` / `POSTMARK_SERVER_TOKEN` / `MAIL_WEBHOOK_URL` | | per provider |

Storage is an interface (`LicenseStore`) with an in-memory implementation (tests/dev), a
Cloudflare KV implementation (binding `LICENSES`), and a JSON-file implementation for the Node
adapter.

## Local ports (this project's range is 4300–4399)

| Process | Port |
| --- | --- |
| Site dev server | 4321 |
| Site preview | 4322 |
| stripe-mock HTTP / HTTPS | 4330 / 4331 |
| Service (Node adapter / `wrangler dev`) | 4340 |
