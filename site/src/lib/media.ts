/**
 * Build-time lookup of media supplied by the app team (see public/media/README.md).
 * Runs only during `astro build` / `astro dev` (server side) — never shipped to the browser.
 */
import fs from 'node:fs';
import path from 'node:path';

const PUBLIC_DIR = path.join(process.cwd(), 'public');

export function hasPublic(rel: string): boolean {
  try {
    return fs.statSync(path.join(PUBLIC_DIR, rel)).isFile();
  } catch {
    return false;
  }
}

/** Width/height from a PNG's IHDR chunk (no image library needed). */
export function pngSize(rel: string): { width: number; height: number } | null {
  try {
    const fd = fs.openSync(path.join(PUBLIC_DIR, rel), 'r');
    const buf = Buffer.alloc(24);
    fs.readSync(fd, buf, 0, 24, 0);
    fs.closeSync(fd);
    if (buf.toString('ascii', 12, 16) !== 'IHDR') return null;
    return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  } catch {
    return null;
  }
}

export const APP_SCREENS = ['home', 'history', 'styles', 'models', 'license', 'onboarding'] as const;
export type AppScreen = (typeof APP_SCREENS)[number];

export interface ScreenShot {
  src: string;
  width: number;
  height: number;
}

/** Light/dark screenshot for a screen; a missing variant falls back to the other one. */
export function appScreenshot(screen: AppScreen): { light: ScreenShot | null; dark: ScreenShot | null } {
  const get = (theme: 'light' | 'dark'): ScreenShot | null => {
    const rel = `media/app/${screen}-${theme}.png`;
    if (!hasPublic(rel)) return null;
    const size = pngSize(rel) ?? { width: 2048, height: 1280 };
    return { src: rel, ...size };
  };
  const light = get('light');
  const dark = get('dark');
  return { light: light ?? dark, dark: dark ?? light };
}

export function hudDemo() {
  return {
    webm: hasPublic('media/demo/hud-demo.webm') ? 'media/demo/hud-demo.webm' : null,
    mp4: hasPublic('media/demo/hud-demo.mp4') ? 'media/demo/hud-demo.mp4' : null,
    poster: hasPublic('media/demo/hud-demo-poster.png') ? 'media/demo/hud-demo-poster.png' : null,
    posterSize: pngSize('media/demo/hud-demo-poster.png'),
  };
}
