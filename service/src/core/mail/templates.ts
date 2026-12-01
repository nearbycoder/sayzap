// License and recovery email content: plain text plus a simple, inline-styled HTML version.
// Every interpolated value is HTML-escaped. No images, no tracking, no remote resources.

export interface RenderedEmail {
  subject: string;
  text: string;
  html: string;
}

export interface EmailContext {
  siteUrl: string;
  downloadUrl: string;
  supportEmail: string | null;
  refundDays: number;
}

export interface LicenseEmailInput extends EmailContext {
  name: string | null;
  email: string;
  licenseKey: string;
  deepLink: string;
  /** https page that opens the app (preferred in emails); falls back to `deepLink`. */
  activateUrl?: string;
  shortId: string;
  test: boolean;
  major: number;
  seats: number;
}

export interface RecoveryEmailInput extends EmailContext {
  email: string;
  licenses: Array<{ licenseKey: string; deepLink: string; activateUrl?: string; shortId: string; issuedAt: number; test: boolean }>;
}

const TAGLINE = "Say it. Zap. It's typed.";
const MONO = "'JetBrains Mono',ui-monospace,SFMono-Regular,Menlo,Consolas,monospace";
const SANS = "-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}

function contactLine(ctx: EmailContext): string {
  return ctx.supportEmail ? `Email ${ctx.supportEmail}.` : 'Just reply to this email.';
}

function contactHtml(ctx: EmailContext): string {
  return ctx.supportEmail
    ? `Email <a href="mailto:${escapeHtml(ctx.supportEmail)}" style="color:#7C5CFF;">${escapeHtml(ctx.supportEmail)}</a>.`
    : 'Just reply to this email.';
}

function refundText(ctx: EmailContext): string | null {
  if (ctx.refundDays <= 0) return null;
  return `Not zapping for you? Ask for a full refund within ${ctx.refundDays} days of purchase, no questions asked. ${contactLine(ctx)}`;
}

function isoDate(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toISOString().slice(0, 10);
}

function coverage(input: { major: number; seats: number }): string {
  const machines = input.seats === 1 ? '1 of your own computers' : `up to ${input.seats} of your own computers`;
  return `every Sayzap ${input.major}.x release, forever, on ${machines} (any mix of Windows, Mac and Linux)`;
}

const TEST_NOTE = 'TEST PURCHASE: no real money moved, and this key is flagged as a test key.';

function layout(opts: { title: string; preheader: string; body: string }): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="light only">
<title>${escapeHtml(opts.title)}</title>
</head>
<body style="margin:0;padding:0;background:#FBF8F3;color:#0F0E14;font-family:${SANS};">
<div style="display:none;max-height:0;overflow:hidden;opacity:0;">${escapeHtml(opts.preheader)}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="background:#FBF8F3;">
<tr><td align="center" style="padding:32px 16px;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:560px;background:#FFFFFF;border-radius:16px;border:1px solid #ECE6DC;">
<tr><td style="padding:32px 28px;font-size:16px;line-height:1.55;">
<p style="margin:0 0 20px;font-family:${MONO};font-size:13px;font-weight:700;letter-spacing:0.08em;color:#7C5CFF;">SAYZAP &#9889;</p>
${opts.body}
<p style="margin:28px 0 0;font-size:14px;color:#6B6577;">${escapeHtml(TAGLINE)}<br>&mdash; Sayzap</p>
</td></tr>
</table>
</td></tr>
</table>
</body>
</html>
`;
}

function keyBlock(key: string): string {
  return `<div style="margin:0 0 16px;padding:14px 16px;background:#0F0E14;color:#FFD23F;border-radius:10px;font-family:${MONO};font-size:13px;line-height:1.5;word-break:break-all;">${escapeHtml(key)}</div>`;
}

function p(html: string, style = ''): string {
  return `<p style="margin:0 0 16px;${style}">${html}</p>`;
}

function testBanner(test: boolean): string {
  return test
    ? `<p style="margin:0 0 20px;padding:10px 14px;background:#FFF1E6;border:1px solid #FF8A3D;border-radius:10px;font-size:14px;color:#0F0E14;">${escapeHtml(TEST_NOTE)}</p>`
    : '';
}

/** The email sent when a purchase completes. */
export function licenseEmail(input: LicenseEmailInput): RenderedEmail {
  const greetingName = input.name?.trim() || null;
  const subject = `${input.test ? '[TEST] ' : ''}Your Sayzap license key (${input.shortId})`;
  const refund = refundText(input);

  const text = [
    ...(input.test ? [TEST_NOTE, ''] : []),
    greetingName ? `Hi ${greetingName},` : 'Hi there,',
    '',
    "You're in. Thanks for buying Sayzap!",
    '',
    `Your license unlocks ${coverage(input)}. Keep this email: it's the backup of your key.`,
    '',
    'ACTIVATE IN ONE CLICK',
    'With Sayzap installed, open this link:',
    input.activateUrl ?? input.deepLink,
    ...(input.activateUrl ? [`(Direct app link: ${input.deepLink})`] : []),
    '',
    'OR PASTE YOUR KEY',
    'Open Sayzap and paste the whole key:',
    input.licenseKey,
    '',
    `License ID:   ${input.shortId}`,
    `Licensed to:  ${input.email}`,
    '',
    `Need the app? Download it: ${input.downloadUrl}`,
    '',
    ...(refund ? [refund, ''] : []),
    `Lost this email someday? Request your key again on ${input.siteUrl}`,
    '',
    TAGLINE,
    '— Sayzap',
    '',
  ].join('\n');

  const body = [
    testBanner(input.test),
    `<h1 style="margin:0 0 16px;font-size:26px;line-height:1.2;font-weight:800;">You're in${greetingName ? `, ${escapeHtml(greetingName)}` : ''}!</h1>`,
    p(`Thanks for buying Sayzap. Your license unlocks ${escapeHtml(coverage(input))}. Keep this email: it's the backup of your key.`),
    p(
      `<a href="${escapeHtml(input.activateUrl ?? input.deepLink)}" style="display:inline-block;background:#7C5CFF;color:#FFFFFF;text-decoration:none;font-weight:700;padding:14px 22px;border-radius:12px;">Activate Sayzap</a>`,
      'margin:0 0 20px;',
    ),
    p('Button not working? Open Sayzap and paste the whole key:', 'font-size:14px;color:#4A4458;'),
    keyBlock(input.licenseKey),
    `<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin:0 0 20px;font-size:14px;">
<tr><td style="padding:2px 16px 2px 0;color:#6B6577;">License ID</td><td style="font-family:${MONO};">${escapeHtml(input.shortId)}</td></tr>
<tr><td style="padding:2px 16px 2px 0;color:#6B6577;">Licensed to</td><td>${escapeHtml(input.email)}</td></tr>
</table>`,
    p(`Need the app? <a href="${escapeHtml(input.downloadUrl)}" style="color:#7C5CFF;font-weight:700;">Download Sayzap</a>.`),
    refund
      ? p(`Not zapping for you? Ask for a full refund within ${input.refundDays} days of purchase, no questions asked. ${contactHtml(input)}`, 'font-size:14px;color:#4A4458;')
      : '',
    p(
      `Lost this email someday? Request your key again on <a href="${escapeHtml(input.siteUrl)}" style="color:#7C5CFF;">${escapeHtml(input.siteUrl.replace(/^https?:\/\//, ''))}</a>.`,
      'font-size:14px;color:#4A4458;',
    ),
  ].join('\n');

  return {
    subject,
    text,
    html: layout({ title: 'Your Sayzap license key', preheader: `Your key unlocks every Sayzap ${input.major}.x release, forever.`, body }),
  };
}

/** The email sent by POST /v1/recover when the address has licenses. */
export function recoveryEmail(input: RecoveryEmailInput): RenderedEmail {
  const n = input.licenses.length;
  const subject = n === 1 ? 'Your Sayzap license key' : `Your Sayzap license keys (${n})`;
  const intro = `Someone (hopefully you) asked us to resend the Sayzap license${n === 1 ? '' : 's'} for ${input.email}. ${n === 1 ? 'Here it is.' : `Here are all ${n}.`}`;
  const blocks = input.licenses.map((l) => {
    const header = `License ${l.shortId} · purchased ${isoDate(l.issuedAt)}${l.test ? ' · TEST KEY' : ''}`;
    return { header, ...l };
  });

  const text = [
    'Hi,',
    '',
    intro,
    '',
    ...blocks.flatMap((b) => [b.header, `Activate: ${b.activateUrl ?? b.deepLink}`, `Key: ${b.licenseKey}`, '']),
    `Need the app? Download it: ${input.downloadUrl}`,
    '',
    "Didn't ask for this? Ignore this email. Your license is safe and nothing has changed.",
    '',
    TAGLINE,
    '— Sayzap',
    '',
  ].join('\n');

  const body = [
    `<h1 style="margin:0 0 16px;font-size:24px;line-height:1.2;font-weight:800;">Here ${n === 1 ? 'is your key' : 'are your keys'}</h1>`,
    p(escapeHtml(intro)),
    ...blocks.map(
      (b) => `<p style="margin:0 0 8px;font-weight:700;font-size:14px;">${escapeHtml(b.header)}</p>
${p(`<a href="${escapeHtml(b.activateUrl ?? b.deepLink)}" style="display:inline-block;background:#7C5CFF;color:#FFFFFF;text-decoration:none;font-weight:700;padding:10px 18px;border-radius:10px;font-size:14px;">Activate ${escapeHtml(b.shortId)}</a>`, 'margin:0 0 10px;')}
${keyBlock(b.licenseKey)}`,
    ),
    p(`Need the app? <a href="${escapeHtml(input.downloadUrl)}" style="color:#7C5CFF;font-weight:700;">Download Sayzap</a>.`),
    p("Didn't ask for this? Ignore this email. Your license is safe and nothing has changed.", 'font-size:14px;color:#4A4458;'),
  ].join('\n');

  return {
    subject,
    text,
    html: layout({ title: subject, preheader: 'Your Sayzap license, resent at your request.', body }),
  };
}
