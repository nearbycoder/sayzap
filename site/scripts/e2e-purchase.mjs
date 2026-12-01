#!/usr/bin/env node
/**
 * Buys Sayzap through the real buy and success pages in headless Chrome (against the service in
 * mock mode: stripe-mock + simulated, signed webhook) and prints the issued key and deep link.
 *
 *   node scripts/e2e-purchase.mjs [--base http://localhost:4322/sayzap-site/] [--email buyer@example.com]
 *
 * Needs: the site built with PUBLIC_API_BASE pointing at the service and served (npm run preview),
 * the service running in mock mode, and stripe-mock. scripts/e2e/purchase-to-app.sh starts all of
 * it and then activates the real app with the deep link.
 */
import puppeteer from 'puppeteer-core';

const argv = process.argv.slice(2);
const arg = (name, dflt) => {
  const i = argv.indexOf(`--${name}`);
  return i >= 0 ? argv[i + 1] : dflt;
};
const BASE = arg('base', 'http://localhost:4322/sayzap-site/').replace(/\/?$/, '/');
const EMAIL = arg('email', 'buyer@example.com');
const CHROME =
  process.env.CHROME_PATH ||
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : process.platform === 'win32'
      ? 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'
      : '/usr/bin/google-chrome');

const log = (m) => console.error(`  ${m}`);
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ['--no-first-run'] });
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto(`${BASE}buy/`, { waitUntil: 'networkidle0' });
  const banner = await page.$eval('[data-banner]', (el) => (el.hidden ? '' : el.textContent.trim())).catch(() => '');
  log(`buy page loaded; banner: ${banner.replace(/\s+/g, ' ').slice(0, 90)}`);
  const price = await page.$eval('.checkout', (el) => el.closest('main')?.innerText.match(/\$49[\s\S]{0,40}\$69/)?.[0] ?? '').catch(() => '');
  if (!/\$49/.test(price)) log('warning: launch price not found next to the regular price');
  await page.waitForSelector('[data-submit]:not([disabled])', { timeout: 15000 });
  await page.type('[data-email]', EMAIL);
  log(`email entered: ${EMAIL}`);
  // Mock mode: one submit creates the PaymentIntent, simulates the payment (the service signs a
  // payment_intent.succeeded event and runs it through its webhook handler) and goes to /success/.
  const label = await page.$eval('[data-submit]', (el) => el.textContent.trim());
  log(`clicking "${label}"`);
  await Promise.all([page.waitForNavigation({ timeout: 30000 }), page.click('[data-submit]')]);
  log(`success page: ${new URL(page.url()).pathname}`);
  await page.waitForSelector('[data-view-for="issued"]:not([hidden])', { timeout: 60000 });
  const key = await page.$eval('[data-key]', (el) => el.textContent.trim());
  const link = await page.$eval('[data-deeplink]', (el) => el.getAttribute('href'));
  const test = await page.$eval('[data-test-badge]', (el) => !el.hidden);
  if (errors.length) log(`page errors: ${errors.join(' | ')}`);
  if (!/^SZ1-/.test(key) || !link.startsWith('sayzap://activate?key=')) throw new Error(`unexpected key/link: ${key} ${link}`);
  log(`key issued (${key.length} chars${test ? ', test key' : ''})`);

  // The license email links to /activate/#key=… (email apps drop sayzap:// links): that page must
  // show the key, point its button at the app, and clear the key from the address bar.
  await page.goto(`${BASE}activate/#key=${encodeURIComponent(key)}`, { waitUntil: 'networkidle0' });
  const act = await page.evaluate(() => ({
    url: location.href,
    key: document.querySelector('[data-key]')?.textContent,
    href: document.querySelector('[data-deeplink]')?.getAttribute('href'),
  }));
  if (act.key !== key || act.href !== link || act.url.includes('#')) throw new Error(`activate page: ${JSON.stringify(act)}`);
  log('email activation page: shows the key, opens the app, clears the fragment');
  console.log(JSON.stringify({ key, link, test }));
} finally {
  await browser.close();
}
