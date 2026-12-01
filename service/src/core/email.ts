// Email normalization and a pragmatic validity check (not full RFC 5322: no quoted local parts,
// no IP-literal domains — neither is a real buyer address).

/** Trims and lower-cases, exactly like the Rust license signer (`normalize_email`). */
export function normalizeEmail(email: string): string {
  return email.trim().toLowerCase();
}

const LOCAL_FORBIDDEN = /["(),:;<>@[\]\\]/;
const DOMAIN_LABEL = /^[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?$/u;

/** Expects an already-normalized address. Max 254 UTF-8 bytes (the license format's limit). */
export function isValidEmail(email: string): boolean {
  if (new TextEncoder().encode(email).length > 254) return false;
  if (/[\s\p{Cc}]/u.test(email)) return false;
  const at = email.indexOf('@');
  if (at < 1 || at !== email.lastIndexOf('@')) return false;
  const local = email.slice(0, at);
  const domain = email.slice(at + 1);
  if (local.length > 64 || LOCAL_FORBIDDEN.test(local)) return false;
  if (local.startsWith('.') || local.endsWith('.') || local.includes('..')) return false;
  const labels = domain.split('.');
  if (labels.length < 2) return false;
  if (!labels.every((label) => DOMAIN_LABEL.test(label))) return false;
  const tld = labels[labels.length - 1]!;
  return tld.length >= 2 && !/^\d+$/.test(tld);
}
