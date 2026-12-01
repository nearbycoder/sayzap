/**
 * Build-time image generation (runs only inside Astro endpoints during `astro build` / `astro dev`).
 *  - Icons are rasterized from the brand mark (assets/brand/sayzap-icon.svg, copied to src/assets/).
 *  - OG cards are laid out with satori (text becomes vector paths using the real brand fonts)
 *    and rasterized to PNG with sharp.
 */
import fs from 'node:fs';
import path from 'node:path';
import sharp from 'sharp';
import satori from 'satori';

const ROOT = process.cwd();
const read = (rel: string) => fs.readFileSync(path.join(ROOT, rel));

export const ICON_SVG = read('src/assets/sayzap-icon.svg').toString('utf8');

/** The mark cropped to its rounded square (transparent corners). */
export const ICON_SVG_TIGHT = ICON_SVG.replace('viewBox="0 0 1024 1024"', 'viewBox="88 88 848 848"');

/** Full-bleed square variant for apple-touch-icon (iOS applies its own rounding). */
export const ICON_SVG_SQUARE = ICON_SVG.replace('viewBox="0 0 1024 1024"', 'viewBox="100 100 824 824"').replace(
  /rx="186"/g,
  'rx="0"',
);

export async function iconPng(svg: string, size: number, opaque = false): Promise<Buffer> {
  const img = sharp(Buffer.from(svg), { density: 300 }).resize(size, size);
  return (opaque ? img.flatten({ background: '#7C5CFF' }) : img).png({ compressionLevel: 9 }).toBuffer();
}

/** Minimal ICO container holding PNG images (supported by every modern browser). */
export async function iconIco(sizes = [16, 32, 48]): Promise<Buffer> {
  const pngs = await Promise.all(sizes.map((s) => iconPng(ICON_SVG_TIGHT, s)));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(pngs.length, 4);
  const dir = Buffer.alloc(16 * pngs.length);
  let offset = 6 + dir.length;
  pngs.forEach((png, i) => {
    const s = sizes[i];
    const o = i * 16;
    dir.writeUInt8(s >= 256 ? 0 : s, o);
    dir.writeUInt8(s >= 256 ? 0 : s, o + 1);
    dir.writeUInt8(0, o + 2);
    dir.writeUInt8(0, o + 3);
    dir.writeUInt16LE(1, o + 4);
    dir.writeUInt16LE(32, o + 6);
    dir.writeUInt32LE(png.length, o + 8);
    dir.writeUInt32LE(offset, o + 12);
    offset += png.length;
  });
  return Buffer.concat([header, dir, ...pngs]);
}

// ---------------------------------------------------------------------------------------------
// OG cards
// ---------------------------------------------------------------------------------------------
type Node = { type: string; props: Record<string, unknown> & { children?: unknown } };
const h = (type: string, style: Record<string, unknown>, children?: unknown, extra: Record<string, unknown> = {}): Node => ({
  type,
  props: { style, children, ...extra },
});

let fontsCache: { name: string; data: Buffer; weight: 400 | 500 | 700 | 800; style: 'normal' }[] | null = null;
function fonts() {
  fontsCache ??= [
    {
      name: 'Bricolage',
      data: read('node_modules/@fontsource/bricolage-grotesque/files/bricolage-grotesque-latin-800-normal.woff'),
      weight: 800,
      style: 'normal',
    },
    {
      name: 'Bricolage',
      data: read('node_modules/@fontsource/bricolage-grotesque/files/bricolage-grotesque-latin-500-normal.woff'),
      weight: 500,
      style: 'normal',
    },
    {
      name: 'Mono',
      data: read('node_modules/@fontsource/jetbrains-mono/files/jetbrains-mono-latin-700-normal.woff'),
      weight: 700,
      style: 'normal',
    },
  ];
  return fontsCache;
}

const WAVE = ['#7C5CFF', '#9A57F2', '#B852E4', '#D44FC9', '#EE4DA6', '#FF4D8D', '#FF6A78', '#FF8A62', '#FFAB4E', '#FFD23F'];
function waveColor(p: number) {
  return WAVE[Math.min(WAVE.length - 1, Math.round(p * (WAVE.length - 1)))];
}

/** 1200px-wide waveform strip: 60 bars × 12px + 59 gaps × 8px = 1192px. */
function waveform(height: number, seed: number): Node {
  const count = 60;
  const bars: Node[] = [];
  for (let i = 0; i < count; i++) {
    const p = i / (count - 1);
    const env = 0.35 + 0.65 * Math.sin(Math.PI * p);
    const wob = 0.45 + 0.55 * Math.abs(Math.sin(i * 0.9 + seed) * Math.cos(i * 0.37 + seed * 2));
    bars.push(
      h('div', {
        width: 12,
        flexShrink: 0,
        height: Math.max(12, Math.round(height * env * wob)),
        borderRadius: 6,
        backgroundColor: waveColor(p),
      }),
    );
  }
  return h(
    'div',
    { position: 'absolute', left: 4, top: 630 - height / 2 - 10, width: 1192, height, display: 'flex', alignItems: 'center', gap: 8 },
    bars,
  );
}

function hudPill(): Node {
  const bars: Node[] = [];
  const n = 16;
  for (let i = 0; i < n; i++) {
    const c = 1 - Math.abs(i - (n - 1) / 2) / ((n - 1) / 2);
    bars.push(
      h('div', {
        width: 5,
        height: Math.round(8 + 30 * c * (0.55 + 0.45 * Math.abs(Math.sin(i * 1.3)))),
        borderRadius: 4,
        backgroundColor: waveColor(i / (n - 1)),
      }),
    );
  }
  return h(
    'div',
    {
      display: 'flex',
      alignItems: 'center',
      gap: 18,
      height: 76,
      padding: '0 26px 0 14px',
      borderRadius: 999,
      backgroundColor: 'rgba(15,14,20,0.92)',
      border: '2px solid rgba(255,255,255,0.14)',
    },
    [
      h('div', {
        width: 48,
        height: 48,
        borderRadius: 999,
        backgroundImage: 'linear-gradient(135deg, #7C5CFF, #C14BE6 58%, #FF4D8D)',
      }),
      h('div', { display: 'flex', alignItems: 'center', gap: 5 }, bars),
      h('div', { fontFamily: 'Mono', fontSize: 20, fontWeight: 700, letterSpacing: 2, color: '#FBF8F3' }, 'LISTENING'),
    ],
  );
}

function logo(size: number): Node {
  return h('img', { width: size, height: size }, undefined, {
    src: `data:image/svg+xml;base64,${Buffer.from(ICON_SVG_TIGHT).toString('base64')}`,
    width: size,
    height: size,
  });
}

export type OgVariant = 'home' | 'buy';

export async function ogPng(variant: OgVariant): Promise<Buffer> {
  const isBuy = variant === 'buy';
  const headline: Node = isBuy
    ? h('div', { display: 'flex', flexDirection: 'column' }, [
        h('div', { display: 'flex', alignItems: 'flex-end', gap: 24 }, [
          h('div', { fontSize: 190, fontWeight: 800, letterSpacing: -10, lineHeight: 0.82, color: '#FBF8F3' }, '$49'),
          h('div', { display: 'flex', flexDirection: 'column', gap: 10, paddingBottom: 10 }, [
            h(
              'div',
              { fontSize: 56, fontWeight: 800, color: '#BCB6CC', textDecoration: 'line-through', textDecorationColor: '#FF4D8D' },
              '$69',
            ),
            h(
              'div',
              {
                display: 'flex',
                padding: '6px 14px',
                borderRadius: 999,
                backgroundColor: '#FF4D8D',
                color: '#0F0E14',
                fontFamily: 'Mono',
                fontSize: 20,
                fontWeight: 700,
                letterSpacing: 1,
              },
              'LAUNCH PRICE',
            ),
          ]),
        ]),
        h('div', { fontSize: 76, fontWeight: 800, letterSpacing: -3, color: '#FFD23F', marginTop: 18 }, 'Once. Yours forever.'),
      ])
    : h('div', { display: 'flex', flexDirection: 'column', lineHeight: 0.9 }, [
        h('div', { fontSize: 126, fontWeight: 800, letterSpacing: -6, color: '#FBF8F3' }, 'Say it.'),
        h('div', { fontSize: 126, fontWeight: 800, letterSpacing: -6, color: '#FFD23F' }, 'Zap.'),
        h('div', { fontSize: 126, fontWeight: 800, letterSpacing: -6, color: '#FBF8F3' }, 'It’s typed.'),
      ]);

  const sub = isBuy
    ? 'All 1.x updates · 3 of your computers · Windows, macOS & Linux'
    : 'On-device dictation · Windows · macOS · Linux · Pay once';

  const badge = h(
    'div',
    {
      display: 'flex',
      flexShrink: 0,
      padding: '10px 20px',
      borderRadius: 999,
      backgroundColor: '#FFD23F',
      color: '#0F0E14',
      border: '3px solid #0F0E14',
      fontFamily: 'Mono',
      fontWeight: 700,
      fontSize: 22,
      letterSpacing: 1,
    },
    isBuy ? 'NO SUBSCRIPTION' : '$49 · PAY ONCE',
  );

  const tree = h(
    'div',
    {
      position: 'relative',
      width: 1200,
      height: 630,
      display: 'flex',
      flexDirection: 'column',
      padding: '54px 64px 0',
      overflow: 'hidden',
      backgroundColor: '#0F0E14',
      backgroundImage:
        'radial-gradient(circle at 8% 0%, rgba(124,92,255,0.55), rgba(15,14,20,0) 45%), radial-gradient(circle at 100% 70%, rgba(255,77,141,0.38), rgba(15,14,20,0) 45%)',
      fontFamily: 'Bricolage',
      color: '#FBF8F3',
    },
    [
      h('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: 1072 }, [
        h('div', { display: 'flex', alignItems: 'center', gap: 18 }, [
          logo(68),
          h('div', { fontSize: 50, fontWeight: 800, letterSpacing: -2.5 }, 'sayzap'),
        ]),
        badge,
      ]),
      h('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: 1072, marginTop: 34 }, [
        headline,
        isBuy ? h('div', { display: 'flex' }) : h('div', { display: 'flex', flexShrink: 0, marginTop: 150 }, [hudPill()]),
      ]),
      h('div', { display: 'flex', marginTop: isBuy ? 44 : 26, fontFamily: 'Mono', fontSize: 24, fontWeight: 700, color: '#BCB6CC', letterSpacing: 0.5 }, sub),
      waveform(84, isBuy ? 2.3 : 0.7),
    ],
  );

  const svg = await satori(tree as unknown as Parameters<typeof satori>[0], { width: 1200, height: 630, fonts: fonts() });
  return sharp(Buffer.from(svg)).flatten({ background: '#0F0E14' }).png({ compressionLevel: 9 }).toBuffer();
}
