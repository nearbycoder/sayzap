#!/usr/bin/env node
/**
 * Self-review screenshots + overflow/console-error/broken-image audit with the locally installed Chrome.
 *
 *   npm run build && npm run preview          # serves http://localhost:4322/sayzap-site/
 *   node scripts/screenshots.mjs [--base http://localhost:4322/sayzap-site/]
 *                                [--out screenshots] [--only home,download]
 *                                [--widths 320,390,768,1440] [--themes light,dark]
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
const ONLY = args.only ? args.only.split(',') : null;
const WIDTHS = (args.widths || '320,390,768,1440').split(',').map(Number);
const THEMES = (args.themes || 'light,dark').split(',');
const OUT = path.resolve(args.out || 'screenshots');
const CHROME =
  process.env.CHROME_PATH ||
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : process.platform === 'win32'
      ? 'C:/Program Files/Google/Chrome/Application/chrome.exe'
      : '/usr/bin/google-chrome');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const SHOTS = [
  {
    name: 'home',
    path: '',
    sections: ['#how', '#features', '#cleanup', '#tour', '#privacy', '#platforms', '#compare', '#faq'],
  },
  {
    name: 'home-demo',
    path: '',
    actions: async (page) => {
      await page.waitForSelector('[data-talk]');
      const btn = await page.$('[data-talk]');
      if (!btn) throw new Error('missing [data-talk]');
      await btn.scrollIntoView();
      const box = await btn.boundingBox();
      if (!box) throw new Error('[data-talk] has no bounding box');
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
  { name: 'privacy', path: 'privacy/' },
  { name: '404', path: '404.html' },
];

await mkdir(OUT, { recursive: true });
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  args: ['--no-first-run', '--no-default-browser-check', '--hide-scrollbars'],
});
let problems = 0;
try {
  for (const shot of SHOTS) {
    if (ONLY && !ONLY.includes(shot.name)) continue;
    for (const width of WIDTHS) {
      for (const theme of THEMES) {
        const page = await browser.newPage();
        try {
          const height = width < 600 ? 800 : 900;
          await page.setViewport({ width, height, deviceScaleFactor: 1 });
          await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: theme }]);
          const errors = [];
          page.on('pageerror', (e) => errors.push(String(e)));
          page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
          page.on('response', (res) => {
            if (res.status() >= 400 && !shot.path.includes('404')) {
              errors.push(`HTTP ${res.status()} ${res.url()}`);
            }
          });
          await page.goto(BASE + shot.path, { waitUntil: 'networkidle0' });
          await page.evaluate(() => document.fonts.ready);
          await sleep(shot.wait ?? 350);
          if (shot.actions) await shot.actions(page);
          const tag = `${shot.name}-${width}-${theme}`;
          const shoot = async (suffix = '') => {
            const file = path.join(OUT, `${tag}${suffix ? `-${suffix}` : ''}.png`);
            if (shot.clip) {
              const el = await page.$(shot.clip);
              if (!el) throw new Error(`missing clip selector ${shot.clip}`);
              await el.screenshot({ path: file });
            } else {
              await page.screenshot({ path: file, fullPage: Boolean(shot.fullPage) });
            }
            console.log('✓', path.relative(process.cwd(), file));
          };
          await shoot();
          if (shot.after) await shot.after(page, shoot);
          if (width === 1440 && shot.sections) {
            for (const sel of shot.sections) {
              const el = await page.$(sel);
              if (!el) continue;
              await el.scrollIntoView();
              await sleep(400);
              const file = path.join(OUT, `${tag}-${sel.replace(/[^a-z0-9]/gi, '')}.png`);
              await el.screenshot({ path: file });
              console.log('✓', path.relative(process.cwd(), file));
            }
          }
          const hScroll = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
          if (hScroll > 0) {
            console.error(`! ${tag}: horizontal overflow of ${hScroll}px`);
            problems++;
          }
          const brokenImgs = await page.evaluate(() =>
            [...document.querySelectorAll('img')]
              .filter((img) => img.loading !== 'lazy' && img.complete && img.naturalWidth === 0)
              .map((img) => img.currentSrc || img.src),
          );
          if (brokenImgs.length) {
            console.error(`! ${tag}: broken images:\n  ${brokenImgs.join('\n  ')}`);
            problems++;
          }
          if (errors.length) {
            console.error(`! ${tag}: errors:\n  ${errors.join('\n  ')}`);
            problems++;
          }
        } finally {
          await page.close();
        }
      }
    }
  }
} finally {
  await browser.close();
}
if (problems > 0) process.exit(1);
