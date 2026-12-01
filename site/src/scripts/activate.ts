/**
 * /activate/#key=SZ1-…: shows the key and an "Open Sayzap" button (sayzap://activate?key=…).
 * The key comes from the fragment (never sent to a server) and is removed from the address bar;
 * sessionStorage keeps it for a same-tab reload.
 */
const STORE = 'sayzap-activate';
const root = document.querySelector<HTMLElement>('[data-activate]');
if (root) initActivate(root);

function initActivate(root: HTMLElement) {
  const $ = <T extends HTMLElement = HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  let key = (new URLSearchParams(location.hash.slice(1)).get('key') || '').trim();
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);
  try {
    if (key) sessionStorage.setItem(STORE, key);
    else key = sessionStorage.getItem(STORE) || '';
  } catch {
    /* storage unavailable — fine */
  }
  const valid = /^SZ1-[0-9A-Za-z]{40,}$/.test(key);
  const view = root.querySelector<HTMLElement>(`[data-view-for="${valid ? 'key' : 'none'}"]`)!;
  view.hidden = false;
  view.querySelector<HTMLElement>('[data-focus]')?.focus();
  if (!valid) return;

  $('[data-key]').textContent = key;
  $<HTMLAnchorElement>('[data-deeplink]').href = `sayzap://activate?key=${encodeURIComponent(key)}`;
  const copied = $('[data-copied]');
  $<HTMLButtonElement>('[data-copy-key]').addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(key);
      copied.textContent = 'Copied to clipboard ✓';
    } catch {
      const range = document.createRange();
      range.selectNodeContents($('[data-key]'));
      const sel = getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
      copied.textContent = 'Selected — press Ctrl+C (⌘C on Mac) to copy';
    }
  });
}
