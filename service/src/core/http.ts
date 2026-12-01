// HTTP plumbing shared by the handlers: JSON responses, errors, CORS, body parsing, logging.

export class HttpError extends Error {
  readonly status: number;
  readonly code: string;
  constructor(status: number, code: string) {
    super(code);
    this.name = 'HttpError';
    this.status = status;
    this.code = code;
  }
}

const BASE_HEADERS: Record<string, string> = {
  'content-type': 'application/json; charset=utf-8',
  'cache-control': 'no-store',
  'x-content-type-options': 'nosniff',
  'referrer-policy': 'no-referrer',
};

export function json(status: number, body: unknown, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { ...BASE_HEADERS, ...headers } });
}

/** Reads a small JSON object body. Requires `content-type: application/json` (forces a CORS preflight). */
export async function readJsonObject(request: Request, maxBytes = 16 * 1024): Promise<Record<string, unknown>> {
  const type = request.headers.get('content-type') ?? '';
  if (!/^application\/json\b/i.test(type.trim())) throw new HttpError(415, 'unsupported_media_type');
  const declared = Number(request.headers.get('content-length') ?? '0');
  if (declared > maxBytes) throw new HttpError(413, 'payload_too_large');
  const text = await request.text();
  if (text.length > maxBytes) throw new HttpError(413, 'payload_too_large');
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new HttpError(400, 'invalid_json');
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new HttpError(400, 'invalid_json');
  return value as Record<string, unknown>;
}

export function isAllowedOrigin(origin: string | null, allowed: readonly string[]): origin is string {
  return origin !== null && allowed.includes(origin);
}

/**
 * Adds CORS headers: `Access-Control-Allow-Origin` echoes the request Origin only when it is in
 * ALLOWED_ORIGINS. Responses always carry `Vary: Origin` so caches keep them apart.
 */
export function withCors(response: Response, origin: string | null, allowed: readonly string[]): Response {
  const headers = new Headers(response.headers);
  headers.append('vary', 'Origin');
  if (isAllowedOrigin(origin, allowed)) headers.set('access-control-allow-origin', origin);
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers });
}

/** `OPTIONS` preflight. Unlisted origins get a 204 without CORS headers, which the browser refuses. */
export function preflight(request: Request, allowed: readonly string[]): Response {
  const origin = request.headers.get('origin');
  const headers: Record<string, string> = { vary: 'Origin, Access-Control-Request-Method, Access-Control-Request-Headers' };
  if (isAllowedOrigin(origin, allowed)) {
    headers['access-control-allow-origin'] = origin;
    headers['access-control-allow-methods'] = 'GET, POST, OPTIONS';
    headers['access-control-allow-headers'] = 'Content-Type';
    headers['access-control-max-age'] = '86400';
  }
  return new Response(null, { status: 204, headers });
}

/**
 * Rate-limit bucket for a client IP: IPv4 as is, IPv6 by /64 (one subscriber's whole prefix),
 * IPv4-mapped IPv6 as IPv4.
 */
export function ipBucket(ip: string | null | undefined): string {
  if (!ip) return 'unknown';
  let s = ip.trim().toLowerCase().replace(/%.*$/, '');
  if (s.startsWith('[') && s.endsWith(']')) s = s.slice(1, -1);
  const mapped = /^::ffff:(\d{1,3}(?:\.\d{1,3}){3})$/.exec(s);
  if (mapped) s = mapped[1]!;
  if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(s)) return s;
  if (s.includes(':') && /^[0-9a-f:.]+$/.test(s)) {
    const halves = s.split('::');
    if (halves.length <= 2) {
      const head = halves[0] ? halves[0].split(':') : [];
      const tail = halves.length === 2 && halves[1] ? halves[1].split(':') : [];
      const fill = halves.length === 2 ? Math.max(0, 8 - head.length - tail.length) : 0;
      const groups = [...head, ...Array<string>(fill).fill('0'), ...tail];
      if (groups.length >= 4 && groups.slice(0, 4).every((g) => /^[0-9a-f]{1,4}$/.test(g))) {
        return `${groups.slice(0, 4).map((g) => parseInt(g, 16).toString(16)).join(':')}::/64`;
      }
    }
  }
  return s.replace(/[^0-9a-z:._-]/g, '').slice(0, 64) || 'unknown';
}

export interface Logger {
  info(event: string, fields?: Record<string, unknown>): void;
  warn(event: string, fields?: Record<string, unknown>): void;
  error(event: string, fields?: Record<string, unknown>): void;
}

/** One JSON object per line (Workers Logs and most hosts index these). Never log secrets. */
export const jsonLogger: Logger = {
  info: (event, fields) => console.log(JSON.stringify({ level: 'info', event, ...fields })),
  warn: (event, fields) => console.warn(JSON.stringify({ level: 'warn', event, ...fields })),
  error: (event, fields) => console.error(JSON.stringify({ level: 'error', event, ...fields })),
};

export const silentLogger: Logger = { info: () => {}, warn: () => {}, error: () => {} };

export function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
