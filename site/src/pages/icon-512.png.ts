import type { APIRoute } from 'astro';
import { iconPng, ICON_SVG } from '../lib/brand-images';

export const GET: APIRoute = async () =>
  new Response(new Uint8Array(await iconPng(ICON_SVG, 512)), { headers: { 'Content-Type': 'image/png' } });
