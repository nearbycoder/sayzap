import site from './data/site.json';
import release from './data/release.json';

export const SITE = site;
export const RELEASE = release;

const repoUrl = `https://github.com/${site.repo}`;

export const LINKS = {
  repo: repoUrl,
  releases: `${repoUrl}/releases`,
  latestRelease: `${repoUrl}/releases/latest`,
  tagRelease: `${repoUrl}/releases/tag/${release.tag}`,
  checksums: `${repoUrl}/releases/latest/download/SHA256SUMS.txt`,
  issues: site.issuesUrl,
  license: `${repoUrl}/blob/main/LICENSE`,
  building: `${repoUrl}/blob/main/docs/BUILDING.md`,
  userGuide: `${repoUrl}/blob/main/docs/USER-GUIDE.md`,
  troubleshooting: `${repoUrl}/blob/main/docs/TROUBLESHOOTING.md`,
  architecture: `${repoUrl}/blob/main/ARCHITECTURE.md`,
  security: `${repoUrl}/blob/main/SECURITY.md`,
};

export function assetDownloadUrl(file: string): string {
  if (release.prerelease) {
    return `https://github.com/${release.repo}/releases/download/${release.tag}/${file}`;
  }
  return `https://github.com/${release.repo}/releases/latest/download/${file}`;
}

/** Competitor individual-plan rates as published on their sites (checked Nov 30, 2026). */
export const COMPARISON = {
  checkedOn: site.comparisonCheckedOn,
  checkedOnLabel: 'Nov 30, 2026',
  sources: [
    { name: 'wisprflow.ai', url: 'https://wisprflow.ai/pricing' },
    { name: 'superwhisper.com', url: 'https://superwhisper.com' },
  ],
};
