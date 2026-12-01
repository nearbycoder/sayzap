#!/usr/bin/env node
/**
 * Generates the 1280×640 GitHub repository social preview image at ../docs/images/social-preview.png
 * using the same Satori + Sharp brand fonts and mark as the website OG card.
 */
import fs from 'node:fs';
import path from 'node:path';
import sharp from 'sharp';
import satori from 'satori';

const SITE_DIR = path.resolve(import.meta.dirname, '..');
const OUT = path.resolve(SITE_DIR, '..', 'docs', 'images', 'social-preview.png');
const read = (rel) => fs.readFileSync(path.join(SITE_DIR, rel));

const ICON_SVG = read('src/assets/sayzap-icon.svg').toString('utf8');
const ICON_SVG_TIGHT = ICON_SVG.replace('viewBox="0 0 1024 1024"', 'viewBox="88 88 848 848"');
const HOME_DARK = read('../docs/images/home-dark.png');

const fonts = [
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

const h = (type, style, children, extra = {}) => ({ type, props: { style, children, ...extra } });
const WAVE = ['#7C5CFF', '#9A57F2', '#B852E4', '#D44FC9', '#EE4DA6', '#FF4D8D', '#FF6A78', '#FF8A62', '#FFAB4E', '#FFD23F'];
const waveColor = (p) => WAVE[Math.min(WAVE.length - 1, Math.round(p * (WAVE.length - 1)))];

function hudPill() {
  const bars = [];
  const n = 14;
  for (let i = 0; i < n; i++) {
    const c = 1 - Math.abs(i - (n - 1) / 2) / ((n - 1) / 2);
    bars.push(
      h('div', {
        width: 4,
        height: Math.round(8 + 22 * c * (0.55 + 0.45 * Math.abs(Math.sin(i * 1.3)))),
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
      gap: 14,
      height: 54,
      padding: '0 20px 0 10px',
      borderRadius: 999,
      backgroundColor: 'rgba(15,14,20,0.95)',
      border: '2px solid rgba(255,255,255,0.2)',
      boxShadow: '0 14px 36px rgba(0,0,0,0.65)',
    },
    [
      h('div', {
        width: 34,
        height: 34,
        borderRadius: 999,
        backgroundImage: 'linear-gradient(135deg, #7C5CFF, #C14BE6 58%, #FF4D8D)',
      }),
      h('div', { display: 'flex', alignItems: 'center', gap: 4 }, bars),
      h('div', { fontFamily: 'Mono', fontSize: 15, fontWeight: 700, letterSpacing: 1.8, color: '#FBF8F3' }, 'LISTENING'),
    ],
  );
}

const width = 1280;
const height = 640;

const tree = h(
  'div',
  {
    position: 'relative',
    width,
    height,
    display: 'flex',
    padding: '44px 52px',
    gap: 44,
    overflow: 'hidden',
    backgroundColor: '#0F0E14',
    backgroundImage:
      'radial-gradient(circle at 8% 5%, rgba(124,92,255,0.58), rgba(15,14,20,0) 48%), radial-gradient(circle at 95% 85%, rgba(255,77,141,0.38), rgba(15,14,20,0) 50%), radial-gradient(circle at 50% 100%, rgba(255,210,63,0.18), rgba(15,14,20,0) 45%)',
    fontFamily: 'Bricolage',
    color: '#FBF8F3',
  },
  [
    // Left column: identity + headline + facts (explicitly fitted inside 552px height)
    h('div', { display: 'flex', flexDirection: 'column', justifyContent: 'space-between', width: 560, height: 552 }, [
      h('div', { display: 'flex', alignItems: 'center', gap: 14 }, [
        h('img', { width: 52, height: 52 }, undefined, {
          src: `data:image/svg+xml;base64,${Buffer.from(ICON_SVG_TIGHT).toString('base64')}`,
          width: 52,
          height: 52,
        }),
        h('div', { fontSize: 40, fontWeight: 800, letterSpacing: -2 }, 'sayzap'),
        h(
          'div',
          {
            display: 'flex',
            marginLeft: 8,
            padding: '5px 13px',
            borderRadius: 999,
            backgroundColor: '#2EE6A6',
            color: '#0F0E14',
            fontFamily: 'Mono',
            fontWeight: 700,
            fontSize: 14,
            letterSpacing: 0.8,
          },
          'MIT OPEN SOURCE',
        ),
      ]),
      h('div', { display: 'flex', flexDirection: 'column', lineHeight: 0.88 }, [
        h('div', { fontSize: 92, fontWeight: 800, letterSpacing: -4.5, color: '#FBF8F3' }, 'Say it.'),
        h('div', { fontSize: 92, fontWeight: 800, letterSpacing: -4.5, color: '#FFD23F' }, 'Zap.'),
        h('div', { fontSize: 92, fontWeight: 800, letterSpacing: -4.5, color: '#FBF8F3' }, 'It’s typed.'),
      ]),
      h('div', { display: 'flex', flexDirection: 'column', gap: 12 }, [
        h(
          'div',
          { fontSize: 22, fontWeight: 500, color: '#D4CFE3', lineHeight: 1.32 },
          'Free, on-device voice dictation for Windows, macOS & Linux.',
        ),
        h(
          'div',
          { fontFamily: 'Mono', fontSize: 14, fontWeight: 700, color: '#2EE6A6', letterSpacing: 0.6 },
          'WHISPER + QWEN3.5 LOCAL · RUST + RUNE · NO ACCOUNT',
        ),
      ]),
    ]),
    // Right column: real app screenshot framed cleanly with floating HUD pill below/overlapping bottom-right
    h(
      'div',
      {
        position: 'relative',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'flex-end',
        justifyContent: 'center',
        width: 572,
        height: 552,
      },
      [
        h(
          'div',
          {
            display: 'flex',
            borderRadius: 18,
            overflow: 'hidden',
            border: '3px solid #7C5CFF',
            boxShadow: '10px 10px 0 #7C5CFF, 0 24px 60px rgba(0,0,0,0.65)',
            width: 560,
            height: 408,
          },
          [
            h('img', { width: 560, height: 408, objectFit: 'cover' }, undefined, {
              src: `data:image/png;base64,${HOME_DARK.toString('base64')}`,
              width: 560,
              height: 408,
            }),
          ],
        ),
        h('div', { display: 'flex', marginTop: 22, marginRight: 6 }, [hudPill()]),
      ],
    ),
  ],
);

const svg = await satori(tree, { width, height, fonts });
const png = await sharp(Buffer.from(svg))
  .flatten({ background: '#0F0E14' })
  .png({ compressionLevel: 9, palette: true, quality: 92 })
  .toBuffer();

fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, png);
console.log(`Wrote ${path.relative(process.cwd(), OUT)} (${Math.round(png.length / 1024)} KB, ${width}x${height})`);
