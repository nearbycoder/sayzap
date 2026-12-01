// `npm run mock`: runs stripe-mock in the foreground on 127.0.0.1:4330 (HTTP) / 4331 (HTTPS).
// Extra arguments are passed through, e.g. `npm run mock -- -verbose`.

import { spawn } from 'node:child_process';
import { findStripeMock, INSTALL_HINT, isStripeMockUp, STRIPE_MOCK_ARGS, STRIPE_MOCK_URL } from './lib/stripe-mock.ts';

const bin = findStripeMock();
if (!bin) {
  console.error(INSTALL_HINT);
  process.exit(1);
}
if (await isStripeMockUp()) {
  console.log(`stripe-mock is already running on ${STRIPE_MOCK_URL}`);
  process.exit(0);
}

console.log(`Starting ${bin} on ${STRIPE_MOCK_URL} (HTTPS on port 4331). Ctrl+C to stop.`);
const child = spawn(bin, [...STRIPE_MOCK_ARGS, ...process.argv.slice(2)], { stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM'] as const) process.on(signal, () => child.kill(signal));
child.on('exit', (code, signal) => process.exit(code ?? (signal ? 0 : 1)));
