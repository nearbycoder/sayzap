// @ts-check
import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';
import mediaWebp from './integrations/media-webp.mjs';
import { readFileSync } from 'node:fs';
import { loadEnv } from 'vite';

const siteData = JSON.parse(readFileSync(new URL('./src/data/site.json', import.meta.url), 'utf8'));

/**
 * Deploy target, configurable at build time via the environment or a .env file (see .env.example):
 *   SITE_ORIGIN      scheme + host the site is served from  (default https://nearbycoder.github.io)
 *   SITE_BASE        path prefix every URL lives under       (default /sayzap-site/ — use "/" on a custom domain)
 *   PUBLIC_API_BASE  checkout/license service (read in the browser bundle; default http://localhost:4340)
 */
const env = { ...loadEnv(process.env.NODE_ENV === 'development' ? 'development' : 'production', process.cwd(), ''), ...process.env };
const origin = (env.SITE_ORIGIN || 'https://nearbycoder.github.io').replace(/\/+$/, '');
const rawBase = env.SITE_BASE ?? '/sayzap-site/';
const base = `/${rawBase.replace(/^\/+|\/+$/g, '')}/`.replace(/^\/\/$/, '/');

// Pages kept out of the sitemap (they also carry <meta name="robots" content="noindex">).
// Legal pages stay out while they're drafts (src/data/site.json → "legalDraft").
const NOINDEX = ['success/', 'activate/', '404/',...(siteData.legalDraft ? ['privacy/', 'terms/', 'refund/'] : [])];

export default defineConfig({
  site: origin,
  base,
  trailingSlash: 'always',
  output: 'static',
  build: {
    format: 'directory',
    // Every page's CSS is small; inlining avoids a render-blocking request on slow connections.
    inlineStylesheets: 'always',
  },
  compressHTML: true,
  devToolbar: { enabled: false },
  vite: {
    // Keep font subsets as files (never base64 in every page's inline CSS).
    build: { assetsInlineLimit: 0 },
  },
  server: { port: 4321, host: false },
  integrations: [
    mediaWebp(),
    sitemap({
      filter: (page) => !NOINDEX.some((p) => page.endsWith(`${base}${p}`)),
    }),
  ],
});
