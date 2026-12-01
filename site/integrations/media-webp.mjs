// Astro integration: after a build, write a .webp twin next to every app screenshot PNG
// (dist/media/app/*.png). Pages reference the .webp via <picture> in production builds only.
import { readdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

export default function mediaWebp() {
  return {
    name: 'sayzap:media-webp',
    hooks: {
      'astro:build:done': async ({ dir, logger }) => {
        const appDir = path.join(fileURLToPath(dir), 'media', 'app');
        let files = [];
        try {
          files = (await readdir(appDir)).filter((f) => f.toLowerCase().endsWith('.png'));
        } catch {
          return; // no screenshots yet
        }
        if (!files.length) return;
        const { default: sharp } = await import('sharp');
        await Promise.all(
          files.map((f) =>
            sharp(path.join(appDir, f))
              .webp({ quality: 82, effort: 5 })
              .toFile(path.join(appDir, f.replace(/\.png$/i, '.webp'))),
          ),
        );
        logger.info(`wrote ${files.length} .webp screenshot twin(s)`);
      },
    },
  };
}
