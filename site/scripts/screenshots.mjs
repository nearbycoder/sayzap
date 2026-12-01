#!/usr/bin/env node
/**
 * Self-review screenshots with the locally installed Chrome (no browser download).
 *
 *   npm run build && npm run preview          # serves http://localhost:4322/sayzap-site/
 *   node scripts/dev-api.mjs                  # optional: mock license service for buy/success shots
 *   node scripts/screenshots.mjs [--base http://localhost:4322/sayzap-site/] [--api http://localhost:4329]
 *                                [--only home,buy] [--widths 360,1440] [--themes light,dark]
 *
 * Writes PNGs to ./screenshots/ (git-ignored).
 */
import puppeteer from 'puppeteer-core';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, a, i, all) => {
    if (a.startsWith('--')) acc.push([a.slice(2), all[i + 1]?.startsWith('--') ? 'true' : (all[i + 1] ?? 'true')]);
    return acc;
  }, []),
);
const BASE = (args.base || 'http://localhost:4322/sayzap-site/').replace(/\/?$/, '/');
const API = (args.api || 'http://localhost:4329').replace(/\/+$/, '');
const ONLY = args.only ? args.only.split(',') : null;
const WIDTHS = (args.widths || '360,1440').split(',').map(Number);
const THEMES = (args.themes || 'light,dark').split(',');
const OUT = path.resolve('screenshots');
const CHROME =
  process.env.CHROME_PATH ||
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : process.platform === 'win32'
      ? 'C:/Program Files/Google/Chrome/Application/chrome.exe'
      : '/usr/bin/google-chrome');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function mockPurchase() {
  try {
    const co = await fetch(`${API}/v1/checkout`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ email: 'buyer@example.com' }),
    }).then((r) => r.json());
    await fetch(`${API}/v1/dev/simulate-payment`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ paymentIntentId: co.paymentIntentId }),
    });
    return `success/?payment_intent=${co.paymentIntentId}&payment_intent_client_secret=${encodeURIComponent(co.clientSecret)}&redirect_status=succeeded`;
  } catch {
    console.warn(`! mock API not reachable at ${API} — success page will show its error state`);
    return 'success/?payment_intent=pi_missing&payment_intent_client_secret=pi_missing_secret_x&redirect_status=succeeded';
  }
}

/** Each shot: { name, path, actions?(page), sections?: [selector...], fullPage? } */
const SHOTS = [
  {
    name: 'home',
    path: '',
    sections: ['#how', '#features', '#cleanup', '#privacy', '#compare', '#pricing', '#faq'],
  },
  {
    name: 'home-demo',
    path: '',
    actions: async (page) => {
      await page.waitForSelector('[data-talk]');
      const btn = await page.$('[data-talk]');
      await btn.scrollIntoView();
      const box = await btn.boundingBox();
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await sleep(1700);
    },
    clip: '[data-demo]',
    after: async (page, shoot) => {
      await page.mouse.up();
      await sleep(1150);
      await shoot('zapped');
      await sleep(2600);
      await shoot('cleaned');
    },
  },
  { name: 'download', path: 'download/' },
  { name: 'changelog', path: 'changelog/' },
  { name: 'buy', path: 'buy/', wait: 900 },
  { name: 'success', path: '__success__', wait: 4500 },
  { name: 'recover', path: 'recover/' },
  { name: 'privacy', path: 'privacy/' },
  { name: '404', path: '404.html' },
];

await mkdir(OUT, { recursive: true });
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  args: ['--no-first-run', '--no-default-browser-check', '--hide-scrollbars'],
});
let successPath = null;
try {
  for (const shot of SHOTS) {
    if (ONLY && !ONLY.includes(shot.name)) continue;
    for (const width of WIDTHS) {
      for (const theme of THEMES) {
        const page = await browser.newPage();
        const height = width < 600 ? 800 : 900;
        await page.setViewport({ width, height, deviceScaleFactor: 1 });
        await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: theme }]);
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
        let p = shot.path;
        if (p === '__success__') p = successPath ??= await mockPurchase();
        await page.goto(BASE + p, { waitUntil: 'networkidle0' });
        await page.evaluate(() => document.fonts.ready);
        await sleep(shot.wait ?? 400);
        if (shot.actions) await shot.actions(page);
        const tag = `${shot.name}-${width}-${theme}`;
        const shoot = async (suffix = '') => {
          const file = path.join(OUT, `${tag}${suffix ? `-${suffix}` : ''}.png`);
          if (shot.clip) {
            const el = await page.$(shot.clip);
            await el.screenshot({ path: file });
          } else {
            await page.screenshot({ path: file, fullPage: Boolean(shot.fullPage) });
          }
          console.log('✓', path.relative(process.cwd(), file));
        };
        await shoot();
        if (shot.after) await shot.after(page, shoot);
        for (const sel of shot.sections ?? []) {
          const el = await page.$(sel);
          if (!el) continue;
          await el.scrollIntoView();
          await sleep(350);
          const file = path.join(OUT, `${tag}-${sel.replace(/[^a-z0-9]/gi, '')}.png`);
          await el.screenshot({ path: file });
          console.log('✓', path.relative(process.cwd(), file));
        }
        const hScroll = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
        if (hScroll > 0) console.warn(`! ${tag}: horizontal overflow of ${hScroll}px`);
        if (errors.length) console.warn(`! ${tag}: console errors:\n  ${errors.join('\n  ')}`);
        await page.close();
      }
    }
  }
} finally {
  await browser.close();
}
