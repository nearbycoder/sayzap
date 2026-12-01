import { describe, expect, it } from 'vitest';
import { loadConfig } from '../src/core/config.ts';
import {
  ConsoleMailer,
  createMailer,
  MailError,
  type OutgoingEmail,
  PostmarkMailer,
  ResendMailer,
  WebhookMailer,
} from '../src/core/mail/mailer.ts';
import { escapeHtml, licenseEmail, recoveryEmail } from '../src/core/mail/templates.ts';
import { verifySignature } from '../src/core/webhook-signature.ts';
import { testEnv } from './helpers.ts';

const message: OutgoingEmail = {
  to: 'buyer@example.com',
  subject: 'Your Sayzap license key (SZ-0123-4567)',
  text: 'plain body',
  html: '<p>html body</p>',
  tag: 'license',
  idempotencyKey: 'sayzap-license-pi_123',
};

function recordingFetch(response: () => Response = () => Response.json({ id: 'email_1' })) {
  const calls: Array<{ url: string; init: RequestInit; headers: Headers; body: any }> = [];
  const fetch = async (input: string | URL | Request, init: RequestInit = {}) => {
    calls.push({ url: String(input), init, headers: new Headers(init.headers), body: JSON.parse(String(init.body)) });
    return response();
  };
  return { fetch, calls };
}

describe('ResendMailer', () => {
  it('POSTs the email to the Resend API with an idempotency key', async () => {
    const { fetch, calls } = recordingFetch();
    await new ResendMailer({ apiKey: 're_test_123', from: 'Sayzap <licenses@sayzap.test>', replyTo: 'support@sayzap.test', fetch }).send(message);
    expect(calls).toHaveLength(1);
    const call = calls[0]!;
    expect(call.url).toBe('https://api.resend.com/emails');
    expect(call.init.method).toBe('POST');
    expect(call.headers.get('authorization')).toBe('Bearer re_test_123');
    expect(call.headers.get('idempotency-key')).toBe('sayzap-license-pi_123');
    expect(call.headers.get('content-type')).toBe('application/json');
    expect(call.body).toEqual({
      from: 'Sayzap <licenses@sayzap.test>',
      to: ['buyer@example.com'],
      subject: message.subject,
      text: 'plain body',
      html: '<p>html body</p>',
      reply_to: 'support@sayzap.test',
      tags: [{ name: 'category', value: 'license' }],
    });
  });

  it('throws MailError on an API error', async () => {
    const { fetch } = recordingFetch(() => Response.json({ message: 'domain not verified' }, { status: 403 }));
    const err = await new ResendMailer({ apiKey: 're_x', from: 'a@b.co', fetch }).send(message).catch((e) => e);
    expect(err).toBeInstanceOf(MailError);
    expect(err.status).toBe(403);
    expect(err.message).toContain('domain not verified');
  });
});

describe('PostmarkMailer', () => {
  it('POSTs to Postmark with tracking disabled', async () => {
    const { fetch, calls } = recordingFetch(() => Response.json({ ErrorCode: 0, Message: 'OK', MessageID: 'x' }));
    await new PostmarkMailer({ serverToken: 'pm-token', from: 'licenses@sayzap.test', fetch }).send(message);
    const call = calls[0]!;
    expect(call.url).toBe('https://api.postmarkapp.com/email');
    expect(call.headers.get('x-postmark-server-token')).toBe('pm-token');
    expect(call.headers.get('accept')).toBe('application/json');
    expect(call.body).toEqual({
      From: 'licenses@sayzap.test',
      To: 'buyer@example.com',
      Subject: message.subject,
      TextBody: 'plain body',
      HtmlBody: '<p>html body</p>',
      Tag: 'license',
      MessageStream: 'outbound',
      TrackOpens: false,
      TrackLinks: 'None',
    });
  });

  it('treats a non-zero ErrorCode or HTTP error as a failure', async () => {
    const http = recordingFetch(() => Response.json({ ErrorCode: 300, Message: 'Invalid email request' }, { status: 422 }));
    await expect(new PostmarkMailer({ serverToken: 't', from: 'a@b.co', fetch: http.fetch }).send(message)).rejects.toBeInstanceOf(MailError);
    const soft = recordingFetch(() => Response.json({ ErrorCode: 406, Message: 'Inactive recipient' }));
    await expect(new PostmarkMailer({ serverToken: 't', from: 'a@b.co', fetch: soft.fetch }).send(message)).rejects.toThrow(/406/);
  });
});

describe('WebhookMailer', () => {
  it('POSTs the rendered email as JSON, signed like a Stripe webhook', async () => {
    const { fetch, calls } = recordingFetch(() => new Response(null, { status: 204 }));
    await new WebhookMailer({ url: 'https://relay.example/hooks/mail', secret: 'whsec_relay', from: 'a@b.co', replyTo: null, fetch }).send(message);
    const call = calls[0]!;
    expect(call.url).toBe('https://relay.example/hooks/mail');
    expect(call.body).toEqual({
      type: 'sayzap.email',
      tag: 'license',
      from: 'a@b.co',
      replyTo: null,
      to: 'buyer@example.com',
      subject: message.subject,
      text: 'plain body',
      html: '<p>html body</p>',
      idempotencyKey: 'sayzap-license-pi_123',
    });
    const check = await verifySignature({ payload: String(call.init.body), header: call.headers.get('x-sayzap-signature'), secret: 'whsec_relay' });
    expect(check.ok).toBe(true);
  });

  it('sends no signature without a secret and fails on non-2xx', async () => {
    const ok = recordingFetch(() => new Response('ok'));
    await new WebhookMailer({ url: 'https://relay.example', from: 'a@b.co', fetch: ok.fetch }).send(message);
    expect(ok.calls[0]!.headers.get('x-sayzap-signature')).toBeNull();
    const bad = recordingFetch(() => new Response('nope', { status: 500 }));
    await expect(new WebhookMailer({ url: 'https://relay.example', from: 'a@b.co', fetch: bad.fetch }).send(message)).rejects.toThrow(/HTTP 500/);
  });
});

describe('ConsoleMailer and createMailer', () => {
  it('prints instead of sending', async () => {
    const lines: string[] = [];
    await new ConsoleMailer({ from: 'Sayzap <l@x.co>', write: (t) => lines.push(t) }).send(message);
    const out = lines.join('\n');
    expect(out).toContain('[console mailer] license email');
    expect(out).toContain('To: buyer@example.com');
    expect(out).toContain(`Subject: ${message.subject}`);
    expect(out).toContain('plain body');
  });

  it('picks the provider from MAIL_PROVIDER', () => {
    const mailer = (extra: Record<string, string>) => createMailer(loadConfig(testEnv(extra)).mail).provider;
    expect(mailer({})).toBe('console');
    expect(mailer({ MAIL_PROVIDER: 'resend', RESEND_API_KEY: 're_1', MAIL_FROM: 'a@b.co' })).toBe('resend');
    expect(mailer({ MAIL_PROVIDER: 'postmark', POSTMARK_SERVER_TOKEN: 't', MAIL_FROM: 'a@b.co' })).toBe('postmark');
    expect(mailer({ MAIL_PROVIDER: 'webhook', MAIL_WEBHOOK_URL: 'https://relay.example' })).toBe('webhook');
  });

  it('reports network failures as MailError', async () => {
    const fetch = async () => {
      throw new TypeError('fetch failed');
    };
    await expect(new ResendMailer({ apiKey: 'k', from: 'a@b.co', fetch }).send(message)).rejects.toMatchObject({ name: 'MailError', status: 0 });
  });
});

describe('license email content', () => {
  const base = {
    siteUrl: 'https://nearbycoder.github.io/sayzap-site',
    downloadUrl: 'https://nearbycoder.github.io/sayzap-site/#download',
    supportEmail: null,
    refundDays: 14,
    name: 'Ada',
    email: 'ada@example.com',
    licenseKey: 'SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYXVD46EKFAVZGPE3F7AC9380EQV665DFJSDAANN5NEP5677RH8SA1ZY8TV8Q9KDCHV2PZCM64EVSH0Q9GPKJ6KV0038',
    deepLink: 'sayzap://activate?key=SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYXVD46EKFAVZGPE3F7AC9380EQV665DFJSDAANN5NEP5677RH8SA1ZY8TV8Q9KDCHV2PZCM64EVSH0Q9GPKJ6KV0038',
    shortId: 'SZ-0123-4567',
    test: false,
    major: 1,
    seats: 3,
  };

  it('contains the key, deep link, short id, download link and refund note', () => {
    const email = licenseEmail(base);
    expect(email.subject).toBe('Your Sayzap license key (SZ-0123-4567)');
    for (const part of [base.licenseKey, base.deepLink, 'License ID:   SZ-0123-4567', 'Licensed to:  ada@example.com', base.downloadUrl, '14 days', 'Hi Ada,']) {
      expect(email.text).toContain(part);
    }
    expect(email.text).toContain('every Sayzap 1.x release, forever, on up to 3 of your own computers');
    expect(email.text).toContain('Just reply to this email.');
    expect(email.text).not.toContain('TEST');
    expect(email.html).toContain(`href="${base.deepLink}"`);
    // With the https activation page, the button goes there and the text keeps the direct link.
    const viaSite = licenseEmail({ ...base, activateUrl: 'https://example.com/activate/#key=SZ1-AAA' });
    expect(viaSite.html).toContain('href="https://example.com/activate/#key=SZ1-AAA"');
    expect(viaSite.text).toContain('https://example.com/activate/#key=SZ1-AAA');
    expect(viaSite.text).toContain(base.deepLink);
    expect(email.html).toContain(base.licenseKey);
    expect(email.html).toContain(`href="${base.downloadUrl}"`);
    expect(email.html).not.toMatch(/<img|<script|https?:\/\/(?!nearbycoder)/);
  });

  it('flags test keys and points refunds at SUPPORT_EMAIL when set', () => {
    const email = licenseEmail({ ...base, test: true, supportEmail: 'help@sayzap.test', name: null });
    expect(email.subject).toBe('[TEST] Your Sayzap license key (SZ-0123-4567)');
    expect(email.text.startsWith('TEST PURCHASE')).toBe(true);
    expect(email.text).toContain('Hi there,');
    expect(email.text).toContain('Email help@sayzap.test.');
    expect(email.html).toContain('mailto:help@sayzap.test');
  });

  it('drops the refund paragraph when REFUND_DAYS=0', () => {
    expect(licenseEmail({ ...base, refundDays: 0 }).text).not.toContain('refund');
  });

  it('escapes everything interpolated into HTML', () => {
    const email = licenseEmail({ ...base, name: '<img src=x onerror=alert(1)>' });
    expect(email.html).not.toContain('<img src=x');
    expect(email.html).toContain('&lt;img src=x onerror=alert(1)&gt;');
    expect(escapeHtml(`"'&<>`)).toBe('&quot;&#39;&amp;&lt;&gt;');
  });
});

describe('recovery email content', () => {
  it('lists every key with its short id and purchase date', () => {
    const email = recoveryEmail({
      siteUrl: 'https://x.test',
      downloadUrl: 'https://x.test/#download',
      supportEmail: null,
      refundDays: 14,
      email: 'buyer@example.com',
      licenses: [
        { licenseKey: 'SZ1-AAA', deepLink: 'sayzap://activate?key=SZ1-AAA', shortId: 'SZ-AAAA-0001', issuedAt: 1_764_547_200, test: false },
        { licenseKey: 'SZ1-BBB', deepLink: 'sayzap://activate?key=SZ1-BBB', shortId: 'SZ-BBBB-0002', issuedAt: 1_796_000_000, test: true },
      ],
    });
    expect(email.subject).toBe('Your Sayzap license keys (2)');
    expect(email.text).toContain('License SZ-AAAA-0001 · purchased 2025-12-01');
    expect(email.text).toContain('License SZ-BBBB-0002 · purchased 2026-11-30 · TEST KEY');
    expect(email.text).toContain('Key: SZ1-AAA');
    expect(email.text).toContain('Activate: sayzap://activate?key=SZ1-BBB');
    expect(email.text).toContain("Didn't ask for this?");
    expect(email.html).toContain('href="sayzap://activate?key=SZ1-AAA"');
  });

  it('uses the singular for one key', () => {
    const email = recoveryEmail({
      siteUrl: 'https://x.test',
      downloadUrl: 'https://x.test/#download',
      supportEmail: null,
      refundDays: 14,
      email: 'b@x.co',
      licenses: [{ licenseKey: 'SZ1-A', deepLink: 'sayzap://activate?key=SZ1-A', shortId: 'SZ-A', issuedAt: 0, test: false }],
    });
    expect(email.subject).toBe('Your Sayzap license key');
    expect(email.text).toContain('Here it is.');
  });
});
