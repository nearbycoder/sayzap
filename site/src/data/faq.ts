/**
 * FAQ copy. Facts come from docs/brand.md — don't add claims that aren't there.
 * Answers are trusted, hand-written HTML (rendered with set:html).
 */
import site from './site.json';

export interface FaqItem {
  id: string;
  q: string;
  a: string;
}

export function faq(url: (path: string) => string): FaqItem[] {
  // Until the support mailbox exists, point to the public GitHub issues page instead.
  const contact = site.supportEmailLive
    ? `Email <a href="mailto:${site.supportEmail}">${site.supportEmail}</a> from your purchase address.`
    : `Contact us via <a href="${site.supportUrl}">GitHub issues</a> (don’t post your key there).`;
  return [
    {
      id: 'subscription',
      q: 'Is there a subscription?',
      a: `<p>No. You pay once — <strong>$${site.price.launch}</strong> at launch, $${site.price.regular} regular — and Sayzap is yours, including every 1.x update.</p>`,
    },
    {
      id: 'machines',
      q: 'How many computers can I use it on?',
      a: `<p>Up to <strong>${site.seats} of your own computers</strong>, in any mix of Windows, macOS and Linux. It’s a personal license: one key, your machines.</p>`,
    },
    {
      id: 'offline',
      q: 'Does activation need the internet?',
      a: `<p>No. Activation is offline — your license key is verified on your machine, so there’s no server to phone. After buying, click <strong>Open Sayzap to activate</strong> (a <code>sayzap://activate?key=…</code> link), or paste the key into <strong>Sayzap › License</strong>.</p>`,
    },
    {
      id: 'updates',
      q: 'Which updates are included?',
      a: `<p>Every 1.x release. Sayzap can check GitHub Releases for new versions — that check is optional and you can switch it off. If there’s ever a Sayzap 2.0, it would be a separate upgrade, and your copy of 1.x keeps working.</p>`,
    },
    {
      id: 'trial',
      q: 'What happens after the 14-day trial?',
      a: `<p>Sayzap keeps working with <strong>${site.freeMinutesPerDay} minutes of dictation a day, free, forever</strong>. The allowance resets at local midnight. Buy any time to remove the limit.</p>`,
    },
    {
      id: 'languages',
      q: 'Which languages does it understand?',
      a: `<p>99 languages, with automatic language detection, using OpenAI’s Whisper models running locally. Just start talking.</p>`,
    },
    {
      id: 'gpu',
      q: 'Do I need a GPU?',
      a: `<p>No. Sayzap uses your GPU when it can — Metal on Mac, Vulkan on Windows and Linux — and falls back to the CPU everywhere else. Pick a smaller or larger model to match your machine.</p>`,
    },
    {
      id: 'requirements',
      q: 'What are the system requirements?',
      a: `<ul>
        <li><strong>Windows</strong> 10 or 11, x64</li>
        <li><strong>macOS</strong> 13 or later, Apple silicon or Intel</li>
        <li><strong>Linux</strong> x64, X11 or Wayland — AppImage or .deb</li>
      </ul>
      <p>Plus a microphone, ≈25–40 MB for the app and ≈60 MB–1.9 GB for a speech model. <a href="${url('download/#requirements')}">Full details</a>.</p>`,
    },
    {
      id: 'models',
      q: 'How big are the models, and where do they come from?',
      a: `<p>From ≈60 MB to 1.9 GB, depending on the model. They download from Hugging Face on first run (or when you choose a different model) and are checksum-verified. After that, dictation runs entirely on your machine.</p>`,
    },
    {
      id: 'warnings',
      q: 'Why does my computer warn me when I open Sayzap?',
      a: `<p>Pre-release builds aren’t code-signed yet, so macOS (Gatekeeper) and Windows (SmartScreen) warn you the first time you open them. That’s expected. <a href="${url('download/#first-launch')}">Here’s how to open it anyway</a>.</p>`,
    },
    {
      id: 'wayland',
      q: 'Does it work on Wayland?',
      a: `<p>Yes. On X11 everything works out of the box. On Wayland, Sayzap goes through your desktop’s portals: global shortcuts for the hold-to-talk key and remote desktop for typing, which you approve once. Recent KDE Plasma and GNOME have both; where they’re missing, Sayzap copies the text and you paste it with Ctrl+V. <a href="${url('download/#first-launch')}">Linux notes</a>.</p>`,
    },
    {
      id: 'refunds',
      q: 'Can I get a refund?',
      a: `<p>Yes — within ${site.refundDays} days of purchase, no questions asked. ${contact} <a href="${url('refund/')}">Refund policy</a>.</p>`,
    },
    {
      id: 'privacy',
      q: 'Is my voice sent anywhere?',
      a: `<p>No. Speech-to-text and cleanup both run on your computer. No account, no telemetry, no analytics. The only network requests are model downloads (Hugging Face) and the optional update check (GitHub Releases).</p>`,
    },
    {
      id: 'lost-key',
      q: 'I lost my license key.',
      a: `<p>No stress. <a href="${url('recover/')}">Recover it here</a> — enter your purchase email and we’ll email every key for that address.</p>`,
    },
  ];
}
