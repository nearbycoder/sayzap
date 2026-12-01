import type { APIRoute } from 'astro';
import { ogPng } from '../lib/brand-images';

export const GET: APIRoute = async () =>
  new Response(new Uint8Array(await ogPng('home')), { headers: { 'Content-Type': 'image/png' } });
