/**
 * Buy page: our own checkout UI around Stripe's Payment Element (docs/service-api.md).
 *
 *   GET /v1/config → mode
 *     test | live → load Stripe.js (this page only) → email → POST /v1/checkout → mount Payment Element
 *                   → stripe.confirmPayment({ elements, confirmParams: { return_url } })
 *     mock        → mock card form → POST /v1/checkout → POST /v1/dev/simulate-payment → success page
 *     unreachable → full design, "checkout isn't live yet" preview, button disabled
 */
import { api, ApiError, apiUsableHere, looksLikeEmail, type Mode, type ServiceConfig } from './api';
import { url } from '../lib/url';
import bricolageUrl from '@fontsource-variable/bricolage-grotesque/files/bricolage-grotesque-latin-opsz-normal.woff2?url';

// ---- Minimal Stripe.js typings (only what we use) ----
interface StripeError {
  type: string;
  message?: string;
}
interface StripeElement {
  mount(el: HTMLElement): void;
  on(event: 'ready' | 'change', cb: (e: { complete?: boolean }) => void): void;
  destroy(): void;
}
interface StripeElements {
  create(type: 'payment', opts?: Record<string, unknown>): StripeElement;
  update(opts: Record<string, unknown>): void;
}
interface StripeInstance {
  elements(opts: Record<string, unknown>): StripeElements;
  confirmPayment(opts: {
    elements: StripeElements;
    confirmParams: { return_url: string };
  }): Promise<{ error?: StripeError }>;
}
type StripeCtor = (key: string) => StripeInstance;
declare global {
  interface Window {
    Stripe?: StripeCtor;
  }
}

const form = document.querySelector<HTMLFormElement>('[data-checkout]');
if (form) initCheckout(form);

function initCheckout(form: HTMLFormElement) {
  const $ = <T extends HTMLElement = HTMLElement>(sel: string) => form.querySelector<T>(sel)!;
  const banner = document.querySelector<HTMLElement>('[data-banner]')!;
  const email = $<HTMLInputElement>('[data-email]');
  const emailError = $('[data-email-error]');
  const payingAs = $('[data-paying-as]');
  const emailShow = $('[data-email-show]');
  const changeEmail = $<HTMLButtonElement>('[data-change-email]');
  const peHost = $('[data-payment-element]');
  const mockSet = $('[data-mock]');
  const formError = $('[data-form-error]');
  const submit = $<HTMLButtonElement>('[data-submit]');
  const submitLabel = $('[data-submit-label]');

  const successUrl = new URL(url('success/'), location.href).href;
  let mode: Mode | 'preview' = 'preview';
  let priceLabel = '$49';
  let stripe: StripeInstance | null = null;
  let elements: StripeElements | null = null;
  let paymentElement: StripeElement | null = null;
  let stripeLoading: Promise<StripeCtor> | null = null;

  type State = 'loading' | 'preview' | 'email' | 'creating' | 'pay' | 'paying';
  const setState = (s: State, label?: string) => {
    form.dataset.state = s;
    const busy = s === 'loading' || s === 'creating' || s === 'paying';
    submit.disabled = busy || s === 'preview';
    submit.setAttribute('aria-busy', String(busy));
    if (label) submitLabel.textContent = label;
  };

  const showError = (msg: string | null) => {
    formError.hidden = !msg;
    formError.textContent = msg ?? '';
  };
  const showEmailError = (msg: string | null) => {
    emailError.hidden = !msg;
    emailError.textContent = msg ?? '';
    email.setAttribute('aria-invalid', String(Boolean(msg)));
  };

  const modeChip = $('[data-mode-chip]');
  const fitRibbon = () => {
    // Pad the end of the page so the fixed ribbon never covers the footer (no shift: it's at the very end).
    document.body.style.paddingBottom = banner.hidden ? '' : `${banner.offsetHeight}px`;
  };
  new ResizeObserver(fitRibbon).observe(banner);

  function setBanner(kind: Mode | 'preview') {
    banner.replaceChildren();
    modeChip.hidden = kind === 'live';
    modeChip.textContent = kind === 'test' ? 'Test' : kind === 'mock' ? 'Mock' : 'Preview';
    if (kind === 'live') {
      banner.hidden = true;
      fitRibbon();
      return;
    }
    const p = (html: string) => {
      const el = document.createElement('p');
      el.innerHTML = html; // static strings only
      return el;
    };
    banner.hidden = false;
    if (kind === 'test') {
      banner.append(
        p('<strong>Test mode</strong> — no real charges. Use card <code>4242 4242 4242 4242</code>, any future date, any CVC.'),
      );
    } else if (kind === 'mock') {
      banner.append(
        p('<strong>Mock mode</strong> — local stripe-mock testing. Stripe.js isn’t loaded; the card form is fake and nothing is charged.'),
      );
    } else {
      banner.append(
        p(`<strong>Preview</strong> — checkout isn’t live yet. The free trial is, though: <a href="${url('download/')}">download Sayzap</a>.`),
      );
    }
    fitRibbon();
  }

  function applyPrice(cfg: ServiceConfig) {
    const now = cfg.price.amount / 100;
    const was = cfg.price.regularAmount / 100;
    const fmt = (n: number) => (Number.isInteger(n) ? `$${n}` : `$${n.toFixed(2)}`);
    priceLabel = fmt(now);
    document.querySelectorAll('[data-price-now]').forEach((el) => (el.textContent = fmt(now)));
    document.querySelectorAll('[data-price-was]').forEach((el) => (el.textContent = fmt(was)));
    if (cfg.price.label) document.querySelectorAll('[data-price-label]').forEach((el) => (el.textContent = cfg.price.label));
    $('[data-amount]').textContent = `${fmt(now)}${Number.isInteger(now) ? '.00' : ''} ${cfg.price.currency.toUpperCase()}`;
  }

  // ---- Stripe ----
  function loadStripe(): Promise<StripeCtor> {
    if (window.Stripe) return Promise.resolve(window.Stripe);
    stripeLoading ??= new Promise<StripeCtor>((resolve, reject) => {
      const s = document.createElement('script');
      s.src = 'https://js.stripe.com/v3/';
      s.async = true;
      s.onload = () => (window.Stripe ? resolve(window.Stripe) : reject(new Error('stripe_missing')));
      s.onerror = () => reject(new Error('stripe_load_failed'));
      document.head.append(s);
    });
    return stripeLoading;
  }

  const isDark = () => {
    const t = document.documentElement.dataset.theme;
    return t ? t === 'dark' : window.matchMedia('(prefers-color-scheme: dark)').matches;
  };

  function appearance(dark: boolean) {
    const ink = '#0F0E14';
    const paper = '#FBF8F3';
    const line = dark ? 'rgba(251,248,243,0.22)' : 'rgba(15,14,20,0.22)';
    const muted = dark ? '#BCB6CC' : '#57526A';
    return {
      theme: dark ? 'night' : 'stripe',
      variables: {
        colorPrimary: '#7C5CFF',
        colorBackground: dark ? '#1A1824' : '#FFFFFF',
        colorText: dark ? paper : ink,
        colorTextSecondary: muted,
        colorTextPlaceholder: dark ? '#8C86A0' : '#7A748B',
        colorDanger: dark ? '#FF6FA3' : '#C2185B',
        colorSuccess: dark ? '#2EE6A6' : '#0A7A55',
        colorIcon: muted,
        fontFamily: '"Bricolage Grotesque Variable", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif',
        fontSizeBase: '16px',
        fontWeightNormal: '450',
        fontWeightMedium: '650',
        borderRadius: '14px',
        spacingUnit: '4px',
        gridRowSpacing: '14px',
        focusOutline: 'none',
        focusBoxShadow: '0 0 0 4px rgba(124, 92, 255, 0.35)',
      },
      rules: {
        '.Input': { border: `2px solid ${line}`, boxShadow: 'none', padding: '13px 14px' },
        '.Input:hover': { borderColor: muted },
        '.Input:focus': { borderColor: '#7C5CFF', boxShadow: '0 0 0 4px rgba(124, 92, 255, 0.3)' },
        '.Input--invalid': { borderColor: dark ? '#FF6FA3' : '#C2185B', boxShadow: 'none' },
        '.Label': {
          fontFamily: 'ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace',
          fontSize: '12px',
          fontWeight: '600',
          letterSpacing: '0.08em',
          textTransform: 'uppercase',
          color: muted,
        },
        '.Tab': { border: `2px solid ${line}`, boxShadow: 'none', borderRadius: '14px' },
        '.Tab:hover': { borderColor: muted },
        '.Tab--selected': {
          borderColor: dark ? '#FFD23F' : ink,
          boxShadow: `3px 3px 0 ${dark ? '#7C5CFF' : ink}`,
        },
        '.Tab--selected:focus': { boxShadow: '0 0 0 4px rgba(124, 92, 255, 0.35)' },
        '.Block': { border: `2px solid ${line}`, boxShadow: 'none' },
      },
    };
  }

  function stripeFonts() {
    // Stripe's iframe can only load https fonts; on http (local dev) it falls back to system fonts.
    if (location.protocol !== 'https:') return [];
    const src = `url(${new URL(bricolageUrl, location.href).href})`;
    return ['400', '600', '700'].map((weight) => ({ family: 'Bricolage Grotesque Variable', src, weight }));
  }

  window.addEventListener('sayzap:theme', () => elements?.update({ appearance: appearance(isDark()) }));

  // ---- Flow ----
  async function boot() {
    setState('loading', 'Loading checkout…');
    let cfg: ServiceConfig;
    try {
      if (!apiUsableHere()) throw new ApiError(0, 'not_configured');
      cfg = await api.config();
    } catch {
      return enterPreview();
    }
    mode = cfg.mode;
    applyPrice(cfg);
    setBanner(mode);
    form.dataset.mode = mode;
    if (mode === 'mock') {
      mockSet.hidden = false;
      setState('email', `Pay ${priceLabel} (mock)`);
      return;
    }
    if (!cfg.publishableKey) return enterPreview();
    try {
      const Stripe = await loadStripe();
      stripe = Stripe(cfg.publishableKey);
    } catch {
      showError('The secure payment form couldn’t load. A content blocker may be stopping js.stripe.com — allow it and refresh.');
      setState('preview', `Pay ${priceLabel}`);
      return;
    }
    setState('email', 'Continue to payment');
  }

  function enterPreview() {
    mode = 'preview';
    form.dataset.mode = 'preview';
    setBanner('preview');
    setState('preview', `Pay ${priceLabel}`);
  }

  function readEmail(): string | null {
    const v = email.value.trim();
    if (!v) {
      showEmailError('Enter the email address your license key should go to.');
      email.focus();
      return null;
    }
    if (!looksLikeEmail(v)) {
      showEmailError('That email address doesn’t look quite right.');
      email.focus();
      return null;
    }
    showEmailError(null);
    return v;
  }

  function explain(err: unknown): string {
    if (err instanceof ApiError) {
      if (err.code === 'invalid_email') return 'The license service didn’t accept that email address — please check it.';
      if (err.code === 'network') return 'Couldn’t reach the checkout service. Check your connection and try again.';
      if (err.code === 'rate_limited') return 'Too many attempts — please wait a minute and try again.';
    }
    return 'Something went wrong starting checkout. Nothing was charged — please try again.';
  }

  async function startStripeCheckout(addr: string) {
    setState('creating', 'Preparing secure payment…');
    try {
      const co = await api.checkout(addr);
      if (!stripe) throw new Error('stripe_not_ready');
      elements = stripe.elements({
        clientSecret: co.clientSecret,
        appearance: appearance(isDark()),
        fonts: stripeFonts(),
        loader: 'auto',
      });
      paymentElement?.destroy();
      paymentElement = elements.create('payment', {
        layout: { type: 'tabs' },
        defaultValues: { billingDetails: { email: addr } },
      });
      peHost.hidden = false;
      paymentElement.mount(peHost);
      email.readOnly = true;
      emailShow.textContent = addr;
      payingAs.hidden = false;
      setState('pay', `Pay ${priceLabel}`);
    } catch (err) {
      if (err instanceof ApiError && err.code === 'invalid_email') showEmailError(explain(err));
      else showError(explain(err));
      setState('email', 'Continue to payment');
    }
  }

  async function confirmStripe() {
    if (!stripe || !elements) return;
    setState('paying', 'Processing…');
    const { error } = await stripe.confirmPayment({ elements, confirmParams: { return_url: successUrl } });
    // Only reached on immediate errors — success redirects to return_url.
    showError(
      error?.message ??
        'Your payment couldn’t be completed. Nothing was charged — please check your details and try again.',
    );
    setState('pay', `Pay ${priceLabel}`);
  }

  async function payMock(addr: string) {
    setState('paying', 'Processing mock payment…');
    try {
      const co = await api.checkout(addr);
      await api.simulatePayment(co.paymentIntentId);
      const q = new URLSearchParams({
        payment_intent: co.paymentIntentId,
        payment_intent_client_secret: co.clientSecret,
        redirect_status: 'succeeded',
      });
      location.assign(`${successUrl}?${q}`);
    } catch (err) {
      if (err instanceof ApiError && err.code === 'invalid_email') showEmailError(explain(err));
      else showError(explain(err));
      setState('email', `Pay ${priceLabel} (mock)`);
    }
  }

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    showError(null);
    const state = form.dataset.state as State;
    if (state === 'pay') return void confirmStripe();
    if (state !== 'email') return;
    const addr = readEmail();
    if (!addr) return;
    if (mode === 'mock') void payMock(addr);
    else void startStripeCheckout(addr);
  });

  email.addEventListener('input', () => {
    if (!emailError.hidden && looksLikeEmail(email.value)) showEmailError(null);
  });

  changeEmail.addEventListener('click', () => {
    paymentElement?.destroy();
    paymentElement = null;
    elements = null;
    peHost.hidden = true;
    payingAs.hidden = true;
    email.readOnly = false;
    setState('email', 'Continue to payment');
    email.focus();
  });

  void boot();
}
