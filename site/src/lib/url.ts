/** The configured base path, always with a trailing slash ("/" or "/sayzap-site/"). */
export const BASE = `${import.meta.env.BASE_URL.replace(/\/+$/, '')}/`;

/**
 * Prefix an internal path with the site base. Pass paths without a leading slash
 * ("download/", "#pricing", "" for the home page). Absolute URLs pass through untouched.
 */
export function url(path = ''): string {
  if (/^[a-z][a-z0-9+.-]*:/i.test(path)) return path;
  return BASE + path.replace(/^\/+/, '');
}
