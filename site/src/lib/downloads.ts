import { RELEASE, assetDownloadUrl } from '../config';
import type { OsId } from './os';

export interface PrimaryDownload {
  href: string;
  file: string;
}

export function assetsForOs(os: OsId) {
  return RELEASE.assets.filter((a) => a.os === os);
}

/** First (recommended) download link per desktop OS, for one-click hero and download buttons. */
export function primaryDownloadsByOs(): Record<OsId, PrimaryDownload | null> {
  const entry = (os: OsId): [OsId, PrimaryDownload | null] => {
    const a = assetsForOs(os)[0];
    return [os, a ? { href: assetDownloadUrl(a.file), file: a.file } : null];
  };
  return Object.fromEntries((['macos', 'windows', 'linux'] as OsId[]).map(entry)) as Record<
    OsId,
    PrimaryDownload | null
  >;
}
