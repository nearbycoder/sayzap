/**
 * FAQ copy. Facts come directly from the Sayzap codebase and docs/brand.md.
 * Answers are trusted, hand-written HTML (rendered with set:html).
 */
import { LINKS } from '../config';

export interface FaqItem {
  id: string;
  q: string;
  a: string;
}

export function faq(url: (path: string) => string): FaqItem[] {
  return [
    {
      id: 'free',
      q: 'Is Sayzap really completely free?',
      a: `<p>Yes — <strong>100% free and open source under the MIT license</strong>. There are no subscriptions, no usage caps, no paid tiers and no account to create. Install it on as many computers as you like.</p>`,
    },
    {
      id: 'source',
      q: 'Where is the source code, and can I build it myself?',
      a: `<p>Everything is on <a href="${LINKS.repo}" rel="noopener">GitHub</a> — the Rust + Rune app, the local Whisper/Qwen engine, packaging scripts and this website. Follow the <a href="${LINKS.building}" rel="noopener">build guide</a> to compile from source on macOS, Windows or Linux.</p>`,
    },
    {
      id: 'privacy',
      q: 'Is my voice sent anywhere?',
      a: `<p>No. Speech-to-text (Whisper via <code>whisper.cpp</code>) and cleanup (Qwen3.5 via <code>llama.cpp</code>) both run locally on your machine. No account, no telemetry, no analytics. The only network calls are downloading models from Hugging Face and an optional update check against GitHub Releases.</p>`,
    },
    {
      id: 'hotkeys',
      q: 'What are the default hotkeys?',
      a: `<p>Hold <strong>Right ⌥ Option</strong> on macOS or <strong>Right Ctrl</strong> on Windows and Linux, speak, and let go. Double-tap the hold key to dictate hands-free, or press <strong>Ctrl+Alt+Space</strong> (<strong>⌃⌥Space</strong> on Mac) to toggle listening. You can customize every shortcut in Settings.</p>`,
    },
    {
      id: 'languages',
      q: 'Which languages does it understand?',
      a: `<p>99 languages with automatic language detection, powered by OpenAI’s open-weight Whisper models running locally. You can leave language on Auto or pin a specific language in Settings.</p>`,
    },
    {
      id: 'gpu',
      q: 'Do I need a dedicated GPU?',
      a: `<p>No. Sayzap uses <strong>Metal</strong> on Mac and <strong>Vulkan</strong> on Windows and Linux when a capable GPU is available, and falls back to your CPU everywhere else. On first run it recommends a speech and cleanup model sized to your RAM and hardware.</p>`,
    },
    {
      id: 'models',
      q: 'How big are the models, and where do they come from?',
      a: `<p>Speech models range from <strong>60 MB</strong> (Whisper Base) to <strong>874 MB</strong> (Large v3 Turbo Q8), and optional Qwen3.5 cleanup models range from <strong>533 MB</strong> to <strong>2.74 GB</strong>. They download from pinned Hugging Face revisions on first run and are SHA-256 verified before use.</p>`,
    },
    {
      id: 'warnings',
      q: 'Why does my OS warn me when I first open Sayzap?',
      a: `<p>Release builds are not yet code-signed with paid developer certificates, so macOS Gatekeeper and Windows SmartScreen show a one-time warning. <a href="${url('download/#first-launch')}">Follow the 20-second first-launch steps</a> — or verify the SHA-256 checksum or build from source.</p>`,
    },
    {
      id: 'wayland',
      q: 'Does it work on Linux Wayland?',
      a: `<p>Yes. On X11, Sayzap uses XTest typing and clipboard paste out of the box. On Wayland, it uses the standard <code>xdg-desktop-portal</code> GlobalShortcuts and RemoteDesktop portals (supported on recent KDE Plasma and GNOME). Where a desktop lacks those portals, Sayzap copies the text to your clipboard so you can paste with Ctrl+V. <a href="${url('download/#first-launch')}">Linux notes</a>.</p>`,
    },
    {
      id: 'updates',
      q: 'How do updates work?',
      a: `<p>Sayzap optionally checks GitHub Releases for a newer version and verifies an Ed25519-signed manifest before offering a download (then verifies the installer’s SHA-256). You can turn update checks off in Settings at any time.</p>`,
    },
    {
      id: 'requirements',
      q: 'What are the system requirements?',
      a: `<ul>
        <li><strong>macOS</strong> 13 (Ventura) or later, Apple silicon or Intel</li>
        <li><strong>Windows</strong> 10 or 11, 64-bit (x64)</li>
        <li><strong>Linux</strong> x64, X11 or Wayland — AppImage or .deb</li>
      </ul>
      <p>Plus a microphone, ~25–45 MB for the app and ~60 MB–3.5 GB depending on the models you pick. <a href="${url('download/#requirements')}">Full system requirements</a>.</p>`,
    },
    {
      id: 'beta-upgrade',
      q: 'I installed v1.0.0-beta.1 — how do I upgrade?',
      a: `<p>Open Sayzap and use the built-in update check, or download <strong>v1.0.0</strong> from the <a href="${url('download/')}">downloads page</a>. Your settings, vocabulary, rules and history carry over automatically, and any leftover beta files are cleaned up on launch.</p>`,
    },
  ];
}
