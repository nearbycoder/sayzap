/**
 * Success page: Stripe redirects here with ?payment_intent, ?payment_intent_client_secret and
 * ?redirect_status. We poll GET /v1/license every ~1.5 s for up to ~60 s, then show the key.
 */
import { api, ApiError, type LicenseResponse } from './api';

type View = 'loading' | 'issued' | 'processing' | 'timeout' | 'failed' | 'invalid' | 'error';
const STORE = 'sayzap-checkout';
const INTERVAL_MS = 1500;
const LIMIT_MS = 60000;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const root = document.querySelector<HTMLElement>('[data-success]');
if (root) initSuccess(root);

function initSuccess(root: HTMLElement) {
  const views = [...root.querySelectorAll<HTMLElement>('[data-view-for]')];
  const $ = <T extends HTMLElement = HTMLElement>(sel: string) => root.querySelector<T>(sel)!;

  // Read the redirect params, then drop them from the address bar (they're secrets: anyone with
  // the client secret could fetch the key). A same-tab refresh still works via sessionStorage.
  const params = new URLSearchParams(location.search);
  let pi = params.get('payment_intent');
  let secret = params.get('payment_intent_client_secret');
  let status = params.get('redirect_status');
  if (pi && secret) {
    try {
      sessionStorage.setItem(STORE, JSON.stringify({ pi, secret, status }));
    } catch {
      /* storage unavailable — fine */
    }
    history.replaceState(null, '', location.pathname);
  } else {
    try {
      const saved = JSON.parse(sessionStorage.getItem(STORE) || 'null') as {
        pi: string;
        secret: string;
        status: string | null;
      } | null;
      if (saved) ({ pi, secret, status } = saved);
    } catch {
      /* ignore */
    }
  }

  function show(view: View, focus = true) {
    root.dataset.view = view;
    for (const v of views) v.hidden = v.dataset.viewFor !== view;
    if (focus && view !== 'loading') views.find((v) => v.dataset.viewFor === view)?.querySelector<HTMLElement>('[data-focus]')?.focus();
  }

  // Lively (and true) status lines while we wait — see docs/license-format.md.
  const lines = [
    'Checking the payment',
    'Picking a random 64-bit license id',
    'Signing it with Ed25519',
    'Encoding in Crockford Base32',
    'Charging the bolt',
    'Almost there…',
  ];
  let tick = 0;
  const tickers = [root.querySelector<HTMLElement>('[data-ticker]'), root.querySelector<HTMLElement>('[data-ticker-2]')];
  const ticker = window.setInterval(() => {
    tick = Math.min(tick + 1, lines.length - 1);
    if (tickers[0]) tickers[0].textContent = lines[tick];
  }, 1700);

  function issued(r: Extract<LicenseResponse, { status: 'issued' }>) {
    clearInterval(ticker);
    const key = r.licenseKey;
    // Only ever link to our own scheme.
    const deepLink = /^sayzap:\/\/activate\?key=/.test(r.deepLink) ? r.deepLink : `sayzap://activate?key=${encodeURIComponent(key)}`;
    $('[data-key]').textContent = key;
    $('[data-email]').textContent = r.email || 'your purchase address';
    $('[data-short-id]').textContent = r.shortId ? `Ref ${r.shortId}` : '';
    $('[data-test-badge]').hidden = !r.test;
    $<HTMLAnchorElement>('[data-deeplink]').href = deepLink;
    show('issued');
  }

  async function poll() {
    if (!pi || !secret) return show('invalid');
    const started = Date.now();
    let failures = 0;
    while (Date.now() - started < LIMIT_MS) {
      try {
        const r = await api.license(pi, secret);
        if (r.status === 'issued') return issued(r);
        failures = 0;
      } catch (err) {
        if (err instanceof ApiError && [400, 403, 404].includes(err.status)) return show('invalid');
        if (err instanceof ApiError && err.code === 'not_configured') return show('error');
        failures++;
      }
      await sleep(INTERVAL_MS);
    }
    show(failures > 3 ? 'error' : 'timeout');
  }

  // Copy key
  const copyBtn = $<HTMLButtonElement>('[data-copy-key]');
  const copied = $('[data-copied]');
  copyBtn.addEventListener('click', async () => {
    const keyEl = $('[data-key]');
    try {
      await navigator.clipboard.writeText(keyEl.textContent || '');
      copied.textContent = 'Copied to clipboard ✓';
    } catch {
      const range = document.createRange();
      range.selectNodeContents(keyEl);
      const sel = window.getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
      copied.textContent = 'Selected — press Ctrl+C (⌘C on Mac) to copy';
    }
    setTimeout(() => (copied.textContent = ''), 3500);
  });

  root.querySelectorAll<HTMLButtonElement>('[data-retry]').forEach((b) =>
    b.addEventListener('click', () => {
      show('loading', false);
      void poll();
    }),
  );

  if (!pi || !secret) {
    clearInterval(ticker);
    show('invalid', false);
    return;
  }
  if (status && status !== 'succeeded' && status !== 'processing') {
    clearInterval(ticker);
    show('failed', false);
    return;
  }
  show(status === 'processing' ? 'processing' : 'loading', false);
  void poll();
}
