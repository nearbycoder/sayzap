// `npm run mock:install`: downloads the official stripe-mock release binary for this machine
// from GitHub into service/.bin/ (git-ignored), verifying a pinned SHA-256.
//
// Pinned to 0.206.0, whose bundled OpenAPI spec is API version 2026-09-30.endive, the version
// the service pins (src/core/stripe.ts). `--dest <dir>` installs somewhere else.

import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SERVICE_DIR } from './lib/stripe-mock.ts';

const VERSION = '0.206.0';
// From the release's stripe-mock_0.206.0_checksums.txt.
const SHA256: Record<string, string> = {
  darwin_amd64: 'bfe2cd0d5da86fb822f3d188d091d8af4c6074ce21b40a89eb08995ef2ff1e93',
  darwin_arm64: 'a476275b472d8e2b12e9a9d0d7815afb5042b13474d282e0addb7cd7ba3dc6d2',
  linux_amd64: 'b6fe5a8f02aaeb5a5001710b304fc93a222f1983a9a6050a38f55cfdc48b8d19',
  linux_arm64: '4211996f385e09a3705d3e7579134c520255261f442d804da0ac0ec7bd39f252',
};

const os = process.platform === 'darwin' ? 'darwin' : process.platform === 'linux' ? 'linux' : null;
const arch = process.arch === 'arm64' ? 'arm64' : process.arch === 'x64' ? 'amd64' : null;
const platform = os && arch ? `${os}_${arch}` : null;
if (!platform || !SHA256[platform]) {
  console.error(`No pinned stripe-mock build for ${process.platform}/${process.arch}. See https://github.com/stripe/stripe-mock/releases`);
  process.exit(1);
}

const destIndex = process.argv.indexOf('--dest');
const destDir = destIndex > 0 && process.argv[destIndex + 1] ? process.argv[destIndex + 1]! : join(SERVICE_DIR, '.bin');
const asset = `stripe-mock_${VERSION}_${platform}.tar.gz`;
const url = `https://github.com/stripe/stripe-mock/releases/download/v${VERSION}/${asset}`;

console.log(`Downloading ${url}`);
const response = await fetch(url, { redirect: 'follow' });
if (!response.ok) {
  console.error(`Download failed: HTTP ${response.status}`);
  process.exit(1);
}
const archive = new Uint8Array(await response.arrayBuffer());
const digest = Buffer.from(await crypto.subtle.digest('SHA-256', archive)).toString('hex');
if (digest !== SHA256[platform]) {
  console.error(`SHA-256 mismatch for ${asset}: got ${digest}, expected ${SHA256[platform]}. Not installing.`);
  process.exit(1);
}

// Unpack in a fresh, empty directory; only the binary is copied out.
const work = mkdtempSync(join(tmpdir(), 'stripe-mock-'));
try {
  const archivePath = join(work, asset);
  writeFileSync(archivePath, archive);
  const unpacked = join(work, 'unpacked');
  mkdirSync(unpacked);
  execFileSync('tar', ['-xzf', archivePath, '-C', unpacked, 'stripe-mock']);
  mkdirSync(destDir, { recursive: true });
  const target = join(destDir, 'stripe-mock');
  copyFileSync(join(unpacked, 'stripe-mock'), target);
  chmodSync(target, 0o755);
  const version = execFileSync(target, ['-version'], { encoding: 'utf8' }).trim();
  console.log(`Installed ${version} at ${target}`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
