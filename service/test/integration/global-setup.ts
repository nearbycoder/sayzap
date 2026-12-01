// Vitest global setup for integration tests: reuse a stripe-mock already on 127.0.0.1:4330,
// or start one (and stop it afterwards).

import { ensureStripeMock } from '../../scripts/lib/stripe-mock.ts';

export default async function setup(): Promise<() => Promise<void>> {
  const handle = await ensureStripeMock();
  return async () => {
    await handle.stop();
  };
}
