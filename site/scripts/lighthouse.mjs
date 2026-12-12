#!/usr/bin/env node
/**
 * Lighthouse (Performance, Accessibility, Best Practices, SEO) across all site pages,
 * mobile + desktop, using the locally installed Chrome.
 *
 *   SITE_ORIGIN=http://localhost:4322 npm run build
 *   npm run preview            # :4322
 *   node scripts/lighthouse.mjs [--base http://localhost:4322/sayzap-site/] [--pages ,download/,changelog/,privacy/] [--runs 1]
 *
 * Building with SITE_ORIGIN matching the tested origin keeps canonical URLs same-origin
 * (Lighthouse's SEO audit fails canonicals that point at another domain).
 * Reports land in ./lighthouse/ (git-ignored).
 */
import lighthouse from 'lighthouse';
import desktopConfig from 'lighthouse/core/config/desktop-config.js';
import * as chromeLauncher from 'chrome-launcher';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';

const argv = process.argv.slice(2);
const arg = (name, dflt) => {
  const i = argv.indexOf(`--${name}`);
  return i >= 0 && argv[i + 1] !== undefined ? argv[i + 1] : dflt;
};
const BASE = arg('base', 'http://localhost:4322/sayzap-site/').replace(/\/?$/, '/');
const PAGES = arg('pages', ',download/,changelog/,privacy/').split(',');
const RUNS = Math.max(1, Math.floor(Number(arg('runs', '1')) || 1));
const CHROME =
  process.env.CHROME_PATH ||
  (process.platform === 'darwin' ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : undefined);
const OUT = path.resolve('lighthouse');
const CATS = ['performance', 'accessibility', 'best-practices', 'seo'];

await mkdir(OUT, { recursive: true });
const rows = [];
const chrome = await chromeLauncher.launch({
  chromePath: CHROME,
  chromeFlags: ['--headless=new', '--no-first-run', '--no-default-browser-check'],
});
try {
  for (const page of PAGES) {
    for (const formFactor of ['mobile', 'desktop']) {
      const runs = [];
      for (let r = 0; r < RUNS; r++) {
        const result = await lighthouse(
          BASE + page,
          { port: chrome.port, output: ['json', 'html'], logLevel: 'error', onlyCategories: CATS },
          formFactor === 'desktop' ? desktopConfig : undefined,
        );
        const lhr = result.lhr;
        const name = `${page.replace(/\W+/g, '') || 'home'}-${formFactor}${RUNS > 1 ? `-${r + 1}` : ''}`;
        await writeFile(path.join(OUT, `${name}.html`), result.report[1]);
        await writeFile(path.join(OUT, `${name}.json`), result.report[0]);
        const score = Object.fromEntries(CATS.map((c) => [c, Math.round((lhr.categories[c]?.score ?? 0) * 100)]));
        const failing = Object.values(lhr.audits)
          .filter(
            (a) =>
              a.score !== null &&
              a.score < 1 &&
              a.scoreDisplayMode !== 'notApplicable' &&
              a.scoreDisplayMode !== 'informative' &&
              a.scoreDisplayMode !== 'manual',
          )
          .map((a) => `${a.id}(${Math.round(a.score * 100)})`);
        const m = lhr.audits;
        runs.push({
          ...score,
          fcp: m['first-contentful-paint']?.displayValue,
          lcp: m['largest-contentful-paint']?.displayValue,
          tbt: m['total-blocking-time']?.displayValue,
          cls: m['cumulative-layout-shift']?.displayValue,
          si: m['speed-index']?.displayValue,
          failing,
        });
      }
      runs.sort((a, b) => a.performance - b.performance);
      const median = runs[Math.floor(runs.length / 2)];
      rows.push({ page: `/${page}`, formFactor, ...median });
    }
  }
} finally {
  await chrome.kill();
}

console.log('\nPage         Form     Perf  A11y  BP   SEO   FCP      LCP      TBT     CLS    SI');
for (const r of rows) {
  console.log(
    `${r.page.padEnd(12)} ${r.formFactor.padEnd(8)} ${String(r.performance).padEnd(5)} ${String(r.accessibility).padEnd(5)} ${String(r['best-practices']).padEnd(4)} ${String(r.seo).padEnd(5)} ${String(r.fcp).padEnd(8)} ${String(r.lcp).padEnd(8)} ${String(r.tbt).padEnd(7)} ${String(r.cls).padEnd(6)} ${r.si}`,
  );
  if (r.failing.length) console.log(`             failing: ${r.failing.join(', ')}`);
}
await writeFile(path.join(OUT, 'summary.json'), JSON.stringify(rows, null, 2));
