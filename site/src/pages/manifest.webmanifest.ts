import type { APIRoute } from 'astro';
import { url } from '../lib/url';

export const GET: APIRoute = () =>
  new Response(
    JSON.stringify(
      {
        name: 'Sayzap — on-device dictation',
        short_name: 'Sayzap',
        description: 'Hold a key. Say it. Zap — clean, punctuated text lands right where your cursor is.',
        start_url: url(''),
        scope: url(''),
        display: 'browser',
        background_color: '#0F0E14',
        theme_color: '#7C5CFF',
        icons: [
          { src: url('icon-192.png'), sizes: '192x192', type: 'image/png' },
          { src: url('icon-512.png'), sizes: '512x512', type: 'image/png' },
          { src: url('favicon.svg'), sizes: 'any', type: 'image/svg+xml' },
        ],
      },
      null,
      2,
    ),
    { headers: { 'Content-Type': 'application/manifest+json' } },
  );
