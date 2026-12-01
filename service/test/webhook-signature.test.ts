import Stripe from 'stripe';
import { describe, expect, it } from 'vitest';
import { computeSignature, parseSignatureHeader, signPayload, verifySignature } from '../src/core/webhook-signature.ts';

const secret = 'whsec_test_0123456789abcdef';
const payload = JSON.stringify({ id: 'evt_1', object: 'event', type: 'payment_intent.succeeded', data: { object: { id: 'pi_1' } } });
const now = 1_796_000_000;

describe('verifySignature', () => {
  it('accepts a correctly signed payload (string or raw bytes)', async () => {
    const header = await signPayload(secret, payload, now);
    expect(header).toMatch(/^t=1796000000,v1=[0-9a-f]{64}$/);
    expect(await verifySignature({ payload, header, secret, nowSeconds: now })).toEqual({ ok: true, timestamp: now });
    const bytes = new TextEncoder().encode(payload);
    expect((await verifySignature({ payload: bytes, header, secret, nowSeconds: now })).ok).toBe(true);
  });

  it('rejects a bad signature, a wrong secret and a modified body', async () => {
    const header = await signPayload(secret, payload, now);
    const flipped = header.replace(/v1=(.)/, (_, c: string) => `v1=${c === '0' ? '1' : '0'}`);
    expect(await verifySignature({ payload, header: flipped, secret, nowSeconds: now })).toEqual({ ok: false, reason: 'signature_mismatch' });
    expect(await verifySignature({ payload, header, secret: 'whsec_other', nowSeconds: now })).toEqual({ ok: false, reason: 'signature_mismatch' });
    expect(await verifySignature({ payload: `${payload} `, header, secret, nowSeconds: now })).toEqual({ ok: false, reason: 'signature_mismatch' });
  });

  it('enforces the 300 s tolerance in both directions', async () => {
    const header = await signPayload(secret, payload, now);
    expect((await verifySignature({ payload, header, secret, nowSeconds: now + 300 })).ok).toBe(true);
    expect(await verifySignature({ payload, header, secret, nowSeconds: now + 301 })).toEqual({ ok: false, reason: 'timestamp_out_of_tolerance' });
    expect((await verifySignature({ payload, header, secret, nowSeconds: now - 300 })).ok).toBe(true);
    expect(await verifySignature({ payload, header, secret, nowSeconds: now - 301 })).toEqual({ ok: false, reason: 'timestamp_out_of_tolerance' });
  });

  it('checks the signature before the clock (an old forged header is still "mismatch")', async () => {
    const header = `t=${now - 10_000},v1=${'0'.repeat(64)}`;
    expect(await verifySignature({ payload, header, secret, nowSeconds: now })).toEqual({ ok: false, reason: 'signature_mismatch' });
  });

  it('accepts when any one of several v1 signatures matches (secret rotation)', async () => {
    const good = await computeSignature(secret, now, payload);
    const stale = await computeSignature('whsec_previous_secret', now, payload);
    const header = `t=${now},v1=${stale},v1=${good},v0=${'f'.repeat(64)}`;
    expect((await verifySignature({ payload, header, secret, nowSeconds: now })).ok).toBe(true);
    const reordered = `v1=${good},t=${now},v1=${stale}`;
    expect((await verifySignature({ payload, header: reordered, secret, nowSeconds: now })).ok).toBe(true);
    const noneMatch = `t=${now},v1=${stale},v1=${'a'.repeat(64)}`;
    expect((await verifySignature({ payload, header: noneMatch, secret, nowSeconds: now })).ok).toBe(false);
  });

  it('ignores v0 and malformed v1 values', async () => {
    const v0only = `t=${now},v0=${await computeSignature(secret, now, payload)}`;
    expect(await verifySignature({ payload, header: v0only, secret, nowSeconds: now })).toEqual({ ok: false, reason: 'no_v1_signature' });
    const junk = `t=${now},v1=nothex,v1=${'a'.repeat(10)}`;
    expect(await verifySignature({ payload, header: junk, secret, nowSeconds: now })).toEqual({ ok: false, reason: 'signature_mismatch' });
  });

  it('rejects missing and malformed headers', async () => {
    expect(await verifySignature({ payload, header: null, secret })).toEqual({ ok: false, reason: 'missing_header' });
    expect(await verifySignature({ payload, header: '', secret })).toEqual({ ok: false, reason: 'missing_header' });
    expect(await verifySignature({ payload, header: 'v1=abc', secret })).toEqual({ ok: false, reason: 'malformed_header' });
    expect(await verifySignature({ payload, header: 't=soon,v1=abc', secret })).toEqual({ ok: false, reason: 'malformed_header' });
  });

  it('tolerates spaces around header items', async () => {
    const sig = await computeSignature(secret, now, payload);
    expect((await verifySignature({ payload, header: ` t=${now} , v1=${sig} `, secret, nowSeconds: now })).ok).toBe(true);
    expect(parseSignatureHeader(`t=${now}, v1=${sig}`)).toEqual({ timestamp: now, v1: [sig] });
  });
});

describe('compatibility with Stripe’s official library (stripe-node)', () => {
  const stripe = new Stripe('sk_test_123');

  it('our Stripe-Signature header passes stripe.webhooks.constructEvent', async () => {
    const header = await signPayload(secret, payload);
    const event = stripe.webhooks.constructEvent(payload, header, secret);
    expect(event.id).toBe('evt_1');
  });

  it("stripe-node's generateTestHeaderString passes our verifier", async () => {
    const timestamp = Math.floor(Date.now() / 1000);
    const header = stripe.webhooks.generateTestHeaderString({ payload, secret, timestamp });
    expect(header).toBe(await signPayload(secret, payload, timestamp));
    expect((await verifySignature({ payload, header, secret })).ok).toBe(true);
  });

  it('agrees with stripe-node on rejection of a tampered body', async () => {
    const header = await signPayload(secret, payload);
    const tampered = payload.replace('pi_1', 'pi_2');
    expect(() => stripe.webhooks.constructEvent(tampered, header, secret)).toThrow();
    expect((await verifySignature({ payload: tampered, header, secret })).ok).toBe(false);
  });
});
