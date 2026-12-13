import site from './data/site.json';
import release from './data/release.json';
import { formatDate } from './lib/format';

export const SITE = site;
export const RELEASE = release;

const repoUrl = `https://github.com/${site.repo}`;
const releaseDownloadBase = `https://github.com/${release.repo}/releases/download/${release.tag}`;

export const LINKS = {
  repo: repoUrl,
  releases: `${repoUrl}/releases`,
  latestRelease: `${repoUrl}/releases/latest`,
  tagRelease: `${repoUrl}/releases/tag/${release.tag}`,
  checksums: `${releaseDownloadBase}/SHA256SUMS.txt`,
  issues: site.issuesUrl,
  license: `${repoUrl}/blob/main/LICENSE`,
  building: `${repoUrl}/blob/main/docs/BUILDING.md`,
  userGuide: `${repoUrl}/blob/main/docs/USER-GUIDE.md`,
  troubleshooting: `${repoUrl}/blob/main/docs/TROUBLESHOOTING.md`,
  architecture: `${repoUrl}/blob/main/ARCHITECTURE.md`,
  security: `${repoUrl}/blob/main/SECURITY.md`,
};

/** Always pin downloads to `release.tag` so files match the displayed SHA-256 hashes. */
export function assetDownloadUrl(file: string): string {
  return `${releaseDownloadBase}/${file}`;
}

/** Competitor individual-plan rates as published on their sites. */
export const COMPARISON = {
  checkedOn: site.comparisonCheckedOn,
  checkedOnLabel: formatDate(site.comparisonCheckedOn),
  sources: [
    { name: 'wisprflow.ai', url: 'https://wisprflow.ai/pricing' },
    { name: 'superwhisper.com', url: 'https://superwhisper.com' },
  ],
};
