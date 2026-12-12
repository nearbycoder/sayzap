export type OsId = 'macos' | 'windows' | 'linux';

export const OS_NAMES: Record<OsId, string> = {
  macos: 'macOS',
  windows: 'Windows',
  linux: 'Linux',
};

/** Detects the visitor's desktop OS, `'mobile'` on phones/tablets, or `null` if unknown. */
export function detectPlatform(): OsId | 'mobile' | null {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string; mobile?: boolean } };
  const ua = navigator.userAgent.toLowerCase();
  const platform = (nav.userAgentData?.platform || navigator.platform || '').toLowerCase();
  if (nav.userAgentData?.mobile || /android|iphone|ipad|ipod/.test(ua)) return 'mobile';
  if (platform.includes('mac') || ua.includes('macintosh')) return navigator.maxTouchPoints > 1 ? 'mobile' : 'macos';
  if (platform.includes('win') || ua.includes('windows')) return 'windows';
  if (ua.includes('cros')) return null;
  if (platform.includes('linux') || ua.includes('linux') || platform.includes('x11')) return 'linux';
  return null;
}

/** Detects a supported desktop OS, returning `null` on mobile or unknown platforms. */
export function detectDesktopOs(): OsId | null {
  const p = detectPlatform();
  return p === 'mobile' ? null : p;
}
