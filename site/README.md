# sayzap-site

Marketing site, downloads and checkout for **Sayzap** — on-device dictation for Windows, macOS and
Linux. Static [Astro](https://astro.build) 7 output plus a few small vanilla-TypeScript islands. No
framework runtime, no analytics, no cookies; fonts are self-hosted. The only third-party request
anywhere is Stripe.js, loaded on `/buy/` only and only when checkout is in `test`/`live` mode.

Copy and facts come from [`docs/brand.md`](../docs/brand.md); checkout follows
[`docs/service-api.md`](../docs/service-api.md); keys follow [`docs/license-format.md`](../docs/license-format.md).

## Commands

| Command | What it does |
| --- | --- |
| `npm install` | Install dependencies (Node ≥ 22.12; developed on Node 26). |
| `npm run dev` | Dev server on **http://localhost:4321/sayzap-site/**. |
| `npm run build` | Static build into `dist/` (includes `.nojekyll`, sitemap, robots.txt, OG/icon PNGs). |
| `npm run preview` | Serve `dist/` on **http://localhost:4322/sayzap-site/**. |
| `npm run dev-api` | Local *mock* of the license service on **:4329** (see below). |
| `npm run lighthouse` | Lighthouse for `/` and `/buy/`, mobile + desktop, with the installed Chrome → `lighthouse/`. |
| `npm run screenshots` | Headless-Chrome screenshots at 360 px and 1440 px, light + dark → `screenshots/`. |

`lighthouse/` and `screenshots/` are git-ignored.

## Configuration (build time)

Set in the environment or a `.env` file (copy [`.env.example`](.env.example)).

| Variable | Default | Used for |
| --- | --- | --- |
| `SITE_BASE` | `/sayzap-site/` | Path prefix for every page, asset and link. Use `/` on a custom domain. |
| `SITE_ORIGIN` | `https://nearbycoder.github.io` | Canonical URLs, sitemap, robots.txt, OG/Twitter image URLs, JSON-LD. |
| `PUBLIC_API_BASE` | `http://localhost:4340` | Checkout/license service base URL (no trailing slash). Baked into the browser bundle; never read from the page URL. |

Custom domain example: `SITE_BASE=/ SITE_ORIGIN=https://sayzap.app PUBLIC_API_BASE=https://api.sayzap.app npm run build`
(and add a `public/CNAME`). The license service must list the site's origin in its `ALLOWED_ORIGINS`.

While `PUBLIC_API_BASE` still points at `localhost` and the page is served from a public origin, the
site never calls it (that can't work and would trigger the browser's local-network prompt): the buy
page shows its "checkout isn't live yet" preview and recover/success say the service isn't reachable.

## Structure

```
site/
├─ astro.config.mjs          base/origin config, sitemap filter, build options
├─ integrations/media-webp.mjs  after build: .webp twins for app screenshots
├─ public/
│  ├─ .nojekyll · favicon.svg
│  └─ media/                 app-team media (see public/media/README.md)
├─ scripts/
│  ├─ dev-api.mjs            mock license service (mock mode, port 4329)
│  ├─ lighthouse.mjs         Lighthouse runner (installed Chrome)
│  └─ screenshots.mjs        screenshot runner (installed Chrome, puppeteer-core)
└─ src/
   ├─ config.ts              typed access to site/release data + API base
   ├─ data/
   │  ├─ site.json           price, trial/free-tier/refund numbers, support email, legalDraft flag
   │  ├─ release.json        current release + downloadable assets  ← app team updates
   │  ├─ changelog.json      release notes, newest first            ← app team updates
   │  ├─ comparison.ts       subscription price comparison (brand.md, checked Nov 30, 2026)
   │  ├─ demo-examples.ts    scripted hero-demo examples
   │  └─ faq.ts              FAQ copy
   ├─ layouts/Base.astro     <head> (SEO, OG/Twitter, JSON-LD, theme bootstrap), header, footer
   ├─ layouts/Legal.astro    legal page shell with the DRAFT notice
   ├─ components/            Header, Footer, Logo, SectionHead, home/* sections
   ├─ scripts/               islands: hero-demo, mic, buy, success, api (service client)
   ├─ lib/                   url() base helper, formatters, build-time media + image generation
   ├─ pages/                 /, download, changelog, buy, success, recover, privacy, terms, refund, 404
   │                         + og.png, og-buy.png, favicon.ico, apple-touch-icon.png, icon-*.png,
   │                           manifest.webmanifest, robots.txt (generated at build time)
   └─ styles/global.css      design tokens (light/dark), base, buttons, forms, prose
```

Internal links always go through `url()` from `src/lib/url.ts`, which prefixes the configured base.

## Updating releases — `src/data/release.json`

```json
{
  "version": "1.0.0-beta.1",
  "tag": "v1.0.0-beta.1",
  "date": "2026-12-01",
  "prerelease": true,
  "repo": "nearbycoder/sayzap-site",
  "assets": [
    { "os": "macos", "label": "macOS (Apple silicon & Intel)", "file": "Sayzap-macOS-universal.dmg", "size": 0, "sha256": "" }
  ]
}
```

- Download links are `https://github.com/<repo>/releases/download/<tag>/<file>` — tag-specific, so
  they work for pre-releases (which GitHub never marks as "latest").
- `os` is `macos` | `windows` | `linux`; the first asset for each OS is the one the auto-detected
  "Download for …" button uses (so list the installer before the portable zip, the AppImage before the .deb).
- `size` is in bytes (`0` shows "—"); `sha256` is lower-case hex (`""` shows "published with the release").
  Get them with `stat -f%z FILE` (macOS) / `stat -c%s FILE` (Linux) and `shasum -a 256 FILE`.
- `prerelease: true` shows the unsigned-build notice and links to the first-launch instructions.
- Version/date also feed the footer, home CTA sticker, changelog header and JSON-LD `softwareVersion`.

## Updating the changelog — `src/data/changelog.json`

`entries` is newest first. Each entry:

```json
{
  "version": "1.0.1",
  "date": "2026-12-15",
  "prerelease": false,
  "title": "Optional one-line headline",
  "summary": "Optional short paragraph.",
  "changes": { "added": [], "changed": [], "fixed": [], "removed": [], "security": [], "known": [] }
}
```

Every key in `changes` is optional; empty lists are skipped. They render as New / Changed / Fixed /
Removed / Security / Known issues, and each release gets an anchor like `/changelog/#v1-0-1`.

## Checkout, success and recovery

- `/buy/` — our own checkout UI around Stripe's **Payment Element**. On load it calls
  `GET /v1/config`:
  - `test` / `live` → loads `https://js.stripe.com/v3/`; email → `POST /v1/checkout` → mounts the
    Payment Element with the returned `clientSecret` (Appearance API themed to the brand, follows the
    light/dark toggle) → `stripe.confirmPayment({ elements, confirmParams: { return_url } })` where
    `return_url` is the absolute `/success/` URL.
  - `mock` → a clearly labelled fake card form; "Pay" calls `/v1/checkout`, then
    `/v1/dev/simulate-payment`, then navigates to `/success/` with the same query parameters Stripe's
    redirect uses (`payment_intent`, `payment_intent_client_secret`, `redirect_status=succeeded`).
  - unreachable / not configured → the full design with a "checkout isn't live yet — preview" ribbon
    and the pay button disabled.
  - Any mode other than `live` shows a fixed, striped mode ribbon plus a chip in the card header.
- `/success/` — reads the Stripe redirect parameters (then removes them from the address bar; they're
  kept in `sessionStorage` for that tab so a refresh still works), polls `GET /v1/license` every 1.5 s
  for up to 60 s, then shows the key with a copy button, **Open Sayzap to activate**
  (`sayzap://activate?key=…`, only ever our own scheme), a download link and paste-in fallback steps.
  Handles `processing`, failed/cancelled redirects, bad links (400/403/404), timeouts and an
  unreachable service.
- `/recover/` — `POST /v1/recover`; always the same neutral confirmation (never reveals whether a
  purchase exists); a 429 gets a "try again in an hour" message.

### Testing locally without Stripe

```sh
npm run dev-api                                   # mock service on :4329
PUBLIC_API_BASE=http://localhost:4329 npm run build && npm run preview
# open http://localhost:4322/sayzap-site/buy/ — mock mode; "Pay" lands on /success/ with a test key
```

`scripts/dev-api.mjs` is a dependency-free stand-in, not the real service: every purchase returns the
public license-format test vector key, and an email containing `+slow` never gets a key (to see the
timeout state). Against the real service in mock mode (stripe-mock), build with
`PUBLIC_API_BASE=http://localhost:4340` instead.

## The hero demo

Scripted — no speech recognition. Examples live in `src/data/demo-examples.ts` (`~word` marks a
filler/self-correction that gets struck, `raw>Fixed` a cleanup correction, optional `rewrite` output
for Email/Notes/Code modes). Hold the button (or hold <kbd>Space</kbd> while it's focused; <kbd>Enter</kbd>
or a plain click plays a whole example). The optional **Use my mic** switch feeds `getUserMedia` into
a Web Audio `AnalyserNode` purely for waveform levels — never recorded, never connected to an output,
never sent anywhere — and stops the device when switched off or when the page is hidden.

## Media from the app team

See [`public/media/README.md`](public/media/README.md): `media/demo/hud-demo.webm` (+ `.mp4`,
`-poster.png`) and `media/app/<home|history|styles|models|license|onboarding>-<light|dark>.png`.
They're detected at build time; until they exist the site shows placeholders.

## Accessibility, motion, privacy

- Landmarks, skip link, one `h1` per page, labelled controls, visible focus rings, native
  `details`/radio controls (work without JS), live-region announcement of the demo result.
- `prefers-reduced-motion`: decorative animation off; the demo still works, with static waveforms.
- Light/dark follows the OS, and the header toggle persists the choice in `localStorage`
  (`sayzap-theme`) — the only thing the site stores, apart from the success page's per-tab
  `sessionStorage` entry.

## Legal pages

`/privacy/`, `/terms/` and `/refund/` are **drafts**: each shows a "DRAFT — pending review by the
owner" notice listing its placeholders, and while `legalDraft` is `true` in `src/data/site.json` they
are `noindex` and left out of the sitemap. Placeholders to fill: `[Company legal name]`,
`[Registered address]`, `[Effective date]`, `[Jurisdiction]`, `[Email provider]`,
`[License service host]`, `[Retention period]`, `[Minimum age]`, `[Transfer safeguards]`,
`[Processing time]`, plus owner decisions on work/commercial use, refunds after 14 days and
duplicate purchases. `support@sayzap.app` is a placeholder address (also in `site.json`).

## Lighthouse

Run against `npm run preview` with a build whose canonical origin matches the tested origin
(Lighthouse fails canonicals that point at another domain):

```sh
npm run dev-api &
SITE_ORIGIN=http://localhost:4322 PUBLIC_API_BASE=http://localhost:4329 npm run build
npm run preview &
node scripts/lighthouse.mjs --runs 3
```

Results (Lighthouse 13.6.0, Chrome 158, Nov 30, 2026 — every one of 3 runs):

| Page | Form factor | Performance | Accessibility | Best Practices | SEO |
| --- | --- | --- | --- | --- | --- |
| `/` | mobile | 100 | 100 | 100 | 100 |
| `/` | desktop | 100 | 100 | 100 | 100 |
| `/buy/` | mobile | 100 | 100 | 100 | 100 |
| `/buy/` | desktop | 100 | 100 | 100 | 100 |

With the checkout service unreachable from localhost, `/buy/` scores 100 / 100 / **96** / 100: Chrome
logs the refused connection as a console error. That can't happen on a public origin with no service
configured (the request is skipped).
