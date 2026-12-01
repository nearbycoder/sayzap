// node:http <-> fetch bridge: turns IncomingMessage into a Web Request, runs the service, and
// writes the Web Response back. Also provides `waitUntil` semantics (drained on close).

import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Service } from '../core/app.ts';
import { errorMessage, jsonLogger, type Logger } from '../core/http.ts';

export interface NodeServerOptions {
  service: Service;
  port: number;
  host: string;
  /** Behind a reverse proxy that sets X-Forwarded-For / CF-Connecting-IP. Default false. */
  trustProxy?: boolean;
  /** Request body limit. Default 1 MiB (Stripe webhooks are well under). */
  maxBodyBytes?: number;
  log?: Logger;
}

export interface RunningServer {
  server: Server;
  url: string;
  /** Stops accepting connections and waits for in-flight background work. */
  close(): Promise<void>;
}

const HOP_BY_HOP = new Set(['connection', 'keep-alive', 'transfer-encoding', 'upgrade', 'host', 'content-length', 'expect']);

class BodyTooLarge extends Error {}

function readBody(req: IncomingMessage, limit: number): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    let size = 0;
    req.on('data', (chunk: Buffer) => {
      size += chunk.length;
      if (size > limit) {
        reject(new BodyTooLarge());
        req.resume();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => resolve(new Uint8Array(Buffer.concat(chunks))));
    req.on('error', reject);
  });
}

function clientIp(req: IncomingMessage, trustProxy: boolean): string | null {
  if (trustProxy) {
    const cf = req.headers['cf-connecting-ip'];
    if (typeof cf === 'string' && cf) return cf.trim();
    const xff = req.headers['x-forwarded-for'];
    const first = (Array.isArray(xff) ? xff[0] : xff)?.split(',')[0]?.trim();
    if (first) return first;
  }
  return req.socket.remoteAddress ?? null;
}

function sendJson(res: ServerResponse, status: number, body: unknown): void {
  res.writeHead(status, { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' });
  res.end(JSON.stringify(body));
}

export async function listen(options: NodeServerOptions): Promise<RunningServer> {
  const log = options.log ?? jsonLogger;
  const maxBodyBytes = options.maxBodyBytes ?? 1024 * 1024;
  const pending = new Set<Promise<unknown>>();

  const server = createServer((req, res) => {
    void (async () => {
      try {
        let host = req.headers.host ?? 'localhost';
        if (!/^[A-Za-z0-9.:[\]-]+$/.test(host)) host = 'localhost';
        const url = new URL(req.url ?? '/', `http://${host}`);
        const headers = new Headers();
        for (const [name, value] of Object.entries(req.headers)) {
          if (value === undefined || HOP_BY_HOP.has(name)) continue;
          if (Array.isArray(value)) for (const v of value) headers.append(name, v);
          else headers.set(name, value);
        }
        const method = req.method ?? 'GET';
        let body: Uint8Array | undefined;
        if (method !== 'GET' && method !== 'HEAD') {
          try {
            body = await readBody(req, maxBodyBytes);
          } catch (err) {
            if (err instanceof BodyTooLarge) return sendJson(res, 413, { error: 'payload_too_large' });
            throw err;
          }
        }
        const request = new Request(url, { method, headers, body: body && body.length > 0 ? body : undefined });
        const response = await options.service.handle(request, {
          clientIp: clientIp(req, options.trustProxy ?? false),
          waitUntil: (promise) => {
            pending.add(promise);
            void promise.finally(() => pending.delete(promise));
          },
        });
        res.statusCode = response.status;
        response.headers.forEach((value, key) => res.setHeader(key, value));
        res.end(response.body ? Buffer.from(await response.arrayBuffer()) : undefined);
      } catch (err) {
        log.error('node_adapter_error', { message: errorMessage(err) });
        if (!res.headersSent) sendJson(res, 500, { error: 'internal_error' });
        else res.end();
      }
    })();
  });

  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(options.port, options.host, () => {
      server.off('error', reject);
      resolve();
    });
  });
  const address = server.address() as AddressInfo;
  const hostForUrl = address.family === 'IPv6' ? `[${address.address}]` : address.address;

  return {
    server,
    url: `http://${hostForUrl}:${address.port}`,
    async close() {
      await new Promise<void>((resolve) => {
        server.close(() => resolve());
        server.closeIdleConnections();
      });
      await Promise.allSettled([...pending]);
    },
  };
}
