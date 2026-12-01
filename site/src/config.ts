import site from './data/site.json';
import release from './data/release.json';

export const SITE = site;
export const RELEASE = release;

/** Legal pages show a DRAFT notice and stay noindex until the owner approves them. */
export const LEGAL_DRAFT: boolean = site.legalDraft;

export const PRICE = {
  launch: site.price.launch,
  regular: site.price.regular,
  currency: site.price.currency,
  launchLabel: `$${site.price.launch}`,
  regularLabel: `$${site.price.regular}`,
};

/** Checkout/license service. Build-time only — never overridable at runtime. */
export const API_BASE: string = (import.meta.env.PUBLIC_API_BASE || 'http://localhost:4340').replace(/\/+$/, '');

/**
 * Where people reach support. Until the support mailbox exists (`supportEmailLive` in
 * site.json), public pages point to the GitHub issues page instead of a placeholder address.
 */
export const SUPPORT = site.supportEmailLive
  ? { href: `mailto:${site.supportEmail}`, label: site.supportEmail }
  : { href: site.supportUrl, label: 'GitHub issues' };

export const LINKS = {
  releases: `https://github.com/${release.repo}/releases`,
  repo: `https://github.com/${release.repo}`,
  support: SUPPORT.href,
};

/** Competitor prices as listed on their own pages (docs/brand.md, checked Nov 30, 2026). */
export const COMPARISON = {
  checkedOn: site.comparisonCheckedOn,
  checkedOnLabel: 'Nov 30, 2026',
  sources: [
    { name: 'wisprflow.ai/pricing', url: 'https://wisprflow.ai/pricing' },
    { name: 'superwhisper.com', url: 'https://superwhisper.com' },
  ],
};
