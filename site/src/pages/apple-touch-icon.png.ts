import type { APIRoute } from 'astro';
import { iconPng, ICON_SVG_SQUARE } from '../lib/brand-images';

export const GET: APIRoute = async () =>
  new Response(new Uint8Array(await iconPng(ICON_SVG_SQUARE, 180, true)), { headers: { 'Content-Type': 'image/png' } });
