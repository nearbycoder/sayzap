// Astro integration: after a build, writes optimal .webp twins (full-res + 800w responsive) next
// to every app screenshot PNG (dist/media/app/*.png) and an 800w .webp poster for the HUD demo.
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

async function smallestWebp(sharpInstance) {
  const [lossless, lossy] = await Promise.all([
    sharpInstance.clone().webp({ lossless: true, effort: 6 }).toBuffer(),
    sharpInstance.clone().webp({ quality: 82, effort: 5 }).toBuffer(),
  ]);
  return lossless.length <= lossy.length ? lossless : lossy;
}

async function runLimited(items, concurrency, fn) {
  let idx = 0;
  const workers = Array.from({ length: Math.min(concurrency, items.length) }, async () => {
    while (idx < items.length) {
      const item = items[idx++];
      await fn(item);
    }
  });
  await Promise.all(workers);
}

export default function mediaWebp() {
  return {
    name: 'sayzap:media-webp',
    hooks: {
      'astro:build:done': async ({ dir, logger }) => {
        const root = fileURLToPath(dir);
        const { default: sharp } = await import('sharp');

        const appDir = path.join(root, 'media', 'app');
        let files = [];
        try {
          files = (await readdir(appDir)).filter((f) => f.toLowerCase().endsWith('.png'));
        } catch {
          // no screenshots yet
        }

        if (files.length) {
          await runLimited(files, 4, async (f) => {
            const src = path.join(appDir, f);
            const stem = f.replace(/\.png$/i, '');
            const input = await readFile(src);
            const [fullBuf, smallBuf] = await Promise.all([
              smallestWebp(sharp(input)),
              sharp(input).resize({ width: 800, withoutEnlargement: true }).webp({ quality: 82, effort: 5 }).toBuffer(),
            ]);
            await Promise.all([
              writeFile(path.join(appDir, `${stem}.webp`), fullBuf),
              writeFile(path.join(appDir, `${stem}-800w.webp`), smallBuf),
            ]);
          });
          logger.info(`wrote ${files.length * 2} .webp screenshot variant(s)`);
        }

        const posterPng = path.join(root, 'media', 'demo', 'hud-demo-poster.png');
        if (existsSync(posterPng)) {
          const posterBuf = await sharp(posterPng)
            .resize({ width: 800, withoutEnlargement: true })
            .webp({ quality: 82, effort: 5 })
            .toBuffer();
          await writeFile(path.join(root, 'media', 'demo', 'hud-demo-poster-800w.webp'), posterBuf);
          logger.info('wrote 800w .webp HUD demo poster');
        }
      },
    },
  };
}
