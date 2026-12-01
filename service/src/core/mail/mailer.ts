// Pluggable email delivery, chosen by MAIL_PROVIDER: console | resend | postmark | webhook.
// Every provider is a single `fetch` call, so all of them run on Workers and Node alike.

import type { MailConfig, MailProviderName } from '../config.ts';
import type { FetchLike } from '../stripe.ts';
import { signPayload } from '../webhook-signature.ts';

export interface OutgoingEmail {
  to: string;
  subject: string;
  text: string;
  html: string;
  /** `license` or `recovery`; sent to providers as a tag/category. */
  tag: 'license' | 'recovery';
  /** Lets providers drop duplicate sends on retries (Resend's `Idempotency-Key`). */
  idempotencyKey?: string;
}

export interface Mailer {
  readonly provider: MailProviderName;
  send(email: OutgoingEmail): Promise<void>;
}

export class MailError extends Error {
  readonly status: number;
  constructor(message: string, status: number) {
    super(message);
    this.name = 'MailError';
    this.status = status;
  }
}

const TIMEOUT_MS = 15_000;

async function postJson(
  fetchImpl: FetchLike,
  provider: string,
  url: string,
  headers: Record<string, string>,
  body: string,
): Promise<Response> {
  let response: Response;
  try {
    response = await fetchImpl(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json', 'user-agent': 'sayzap-service/1.0', ...headers },
      body,
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (cause) {
    throw new MailError(`${provider}: request failed: ${(cause as Error)?.message ?? cause}`, 0);
  }
  if (!response.ok) {
    const detail = (await response.text().catch(() => '')).slice(0, 300);
    throw new MailError(`${provider}: HTTP ${response.status}${detail ? `: ${detail}` : ''}`, response.status);
  }
  return response;
}

/** Prints emails to the log instead of sending them (development, or before a provider is chosen). */
export class ConsoleMailer implements Mailer {
  readonly provider = 'console' as const;
  readonly #from: string;
  readonly #write: (text: string) => void;

  constructor(opts: { from: string; write?: (text: string) => void }) {
    this.#from = opts.from;
    this.#write = opts.write ?? ((text) => console.log(text));
  }

  async send(email: OutgoingEmail): Promise<void> {
    const rule = '─'.repeat(72);
    this.#write(
      [
        `${rule}\n[console mailer] ${email.tag} email (not sent; MAIL_PROVIDER=console)`,
        `From: ${this.#from}`,
        `To: ${email.to}`,
        `Subject: ${email.subject}`,
        '',
        email.text.trimEnd(),
        rule,
      ].join('\n'),
    );
  }
}

/** https://resend.com/docs/api-reference/emails/send-email */
export class ResendMailer implements Mailer {
  readonly provider = 'resend' as const;
  readonly #opts: { apiKey: string; from: string; replyTo: string | null; fetch: FetchLike; apiBase: string };

  constructor(opts: { apiKey: string; from: string; replyTo?: string | null; fetch?: FetchLike; apiBase?: string }) {
    this.#opts = {
      apiKey: opts.apiKey,
      from: opts.from,
      replyTo: opts.replyTo ?? null,
      fetch: opts.fetch ?? ((input, init) => fetch(input, init)),
      apiBase: opts.apiBase ?? 'https://api.resend.com',
    };
  }

  async send(email: OutgoingEmail): Promise<void> {
    const o = this.#opts;
    const headers: Record<string, string> = { authorization: `Bearer ${o.apiKey}` };
    if (email.idempotencyKey) headers['idempotency-key'] = email.idempotencyKey.slice(0, 256);
    await postJson(
      o.fetch,
      'resend',
      `${o.apiBase}/emails`,
      headers,
      JSON.stringify({
        from: o.from,
        to: [email.to],
        subject: email.subject,
        text: email.text,
        html: email.html,
        ...(o.replyTo ? { reply_to: o.replyTo } : {}),
        tags: [{ name: 'category', value: email.tag }],
      }),
    );
  }
}

/** https://postmarkapp.com/developer/api/email-api */
export class PostmarkMailer implements Mailer {
  readonly provider = 'postmark' as const;
  readonly #opts: { serverToken: string; from: string; replyTo: string | null; messageStream: string; fetch: FetchLike; apiBase: string };

  constructor(opts: {
    serverToken: string;
    from: string;
    replyTo?: string | null;
    messageStream?: string;
    fetch?: FetchLike;
    apiBase?: string;
  }) {
    this.#opts = {
      serverToken: opts.serverToken,
      from: opts.from,
      replyTo: opts.replyTo ?? null,
      messageStream: opts.messageStream ?? 'outbound',
      fetch: opts.fetch ?? ((input, init) => fetch(input, init)),
      apiBase: opts.apiBase ?? 'https://api.postmarkapp.com',
    };
  }

  async send(email: OutgoingEmail): Promise<void> {
    const o = this.#opts;
    const response = await postJson(
      o.fetch,
      'postmark',
      `${o.apiBase}/email`,
      { 'x-postmark-server-token': o.serverToken },
      JSON.stringify({
        From: o.from,
        To: email.to,
        Subject: email.subject,
        TextBody: email.text,
        HtmlBody: email.html,
        ...(o.replyTo ? { ReplyTo: o.replyTo } : {}),
        Tag: email.tag,
        MessageStream: o.messageStream,
        // Privacy: no open pixels, and no click-tracking redirects around the sayzap:// link.
        TrackOpens: false,
        TrackLinks: 'None',
      }),
    );
    const result = (await response.json().catch(() => null)) as { ErrorCode?: number; Message?: string } | null;
    if (result && typeof result.ErrorCode === 'number' && result.ErrorCode !== 0) {
      throw new MailError(`postmark: error ${result.ErrorCode}: ${result.Message ?? ''}`, response.status);
    }
  }
}

/**
 * POSTs the rendered email as JSON to MAIL_WEBHOOK_URL (your own relay, Zapier/Make/n8n, …).
 * With MAIL_WEBHOOK_SECRET set, the body is signed like Stripe webhooks:
 * `X-Sayzap-Signature: t=<unix>,v1=<hex HMAC-SHA256(secret, "{t}.{body}")>`.
 */
export class WebhookMailer implements Mailer {
  readonly provider = 'webhook' as const;
  readonly #opts: { url: string; secret: string | null; from: string; replyTo: string | null; fetch: FetchLike };

  constructor(opts: { url: string; secret?: string | null; from: string; replyTo?: string | null; fetch?: FetchLike }) {
    this.#opts = {
      url: opts.url,
      secret: opts.secret ?? null,
      from: opts.from,
      replyTo: opts.replyTo ?? null,
      fetch: opts.fetch ?? ((input, init) => fetch(input, init)),
    };
  }

  async send(email: OutgoingEmail): Promise<void> {
    const o = this.#opts;
    const body = JSON.stringify({
      type: 'sayzap.email',
      tag: email.tag,
      from: o.from,
      replyTo: o.replyTo,
      to: email.to,
      subject: email.subject,
      text: email.text,
      html: email.html,
      idempotencyKey: email.idempotencyKey ?? null,
    });
    const headers: Record<string, string> = {};
    if (o.secret) headers['x-sayzap-signature'] = await signPayload(o.secret, body);
    await postJson(o.fetch, 'webhook', o.url, headers, body);
  }
}

export function createMailer(config: MailConfig, deps: { fetch?: FetchLike; write?: (text: string) => void } = {}): Mailer {
  switch (config.provider) {
    case 'resend':
      return new ResendMailer({ apiKey: config.resendApiKey!, from: config.from, replyTo: config.replyTo, fetch: deps.fetch });
    case 'postmark':
      return new PostmarkMailer({
        serverToken: config.postmarkServerToken!,
        from: config.from,
        replyTo: config.replyTo,
        messageStream: config.postmarkMessageStream,
        fetch: deps.fetch,
      });
    case 'webhook':
      return new WebhookMailer({ url: config.webhookUrl!, secret: config.webhookSecret, from: config.from, replyTo: config.replyTo, fetch: deps.fetch });
    case 'console':
      return new ConsoleMailer({ from: config.from, write: deps.write });
  }
}
