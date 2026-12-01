/**
 * Scripted examples for the hero "hold to talk" demo. Nothing here is real speech recognition —
 * the demo replays these scripts (the optional mic toggle only drives the waveform). Each result
 * is what the real app produced for the same words, spoken (macOS `say`) and run through the
 * release engine: Whisper large-v3-turbo, the rule-based tidy pass, then Qwen3.5 2B in that style.
 *
 * `said` syntax, one token per space-separated word:
 *   ~word        a filler or self-correction the cleanup pass strikes out
 *   raw>Fixed    a word the cleanup pass rewrites (capitalization, punctuation, numbers)
 *   word         kept as-is
 */
export interface DemoExample {
  id: 'chat' | 'email' | 'code' | 'notes';
  /** Segmented-control label. */
  label: string;
  /** Rewrite mode / style shown in the HUD and the stage header. */
  style: string;
  said: string;
  /** Output of the rewrite mode, if it reshapes the cleaned text. */
  rewrite?: { kind: 'email' | 'bullets' | 'code'; title?: string; lines: string[] };
}

export const EXAMPLES: DemoExample[] = [
  {
    id: 'chat',
    label: 'Chat',
    style: 'Chat message',
    said: '~um hey>Hey team>team, the build is green>green, so ~uh we can ship it ~tuesday ~no ~wait wednesday>Wednesday.',
  },
  {
    id: 'email',
    label: 'Email',
    style: 'Email',
    said: '~uh hi>Hi priya>Priya, thanks for the notes yesterday>yesterday. ~um could>Could we ~like move our call to thursday>Thursday at three>3 ~you ~know if that works>works?',
    rewrite: {
      kind: 'email',
      lines: ['Hi Priya,', 'Thanks for the notes yesterday. Could we move our call to Thursday at 3 if that works?'],
    },
  },
  {
    id: 'code',
    label: 'Code',
    style: 'Code comment',
    said: '~um this>This retries the request ~like three times with ~uh exponential backoff>backoff, and then it gives up>up.',
    rewrite: {
      kind: 'code',
      lines: ['// Retries the request three times with', '// exponential backoff, then gives up.'],
    },
  },
  {
    id: 'notes',
    label: 'Notes',
    style: 'Notes (bullets)',
    said: '~okay ~so groceries>Groceries, ~um oat milk, dark roast coffee beans, ~uh limes, and ~like ~you ~know tortillas.',
    rewrite: {
      kind: 'bullets',
      title: 'Groceries',
      lines: ['Oat milk', 'Dark roast coffee beans', 'Limes', 'Tortillas'],
    },
  },
];

export interface Token {
  raw: string;
  filler: boolean;
  fix?: string;
}

export function tokenize(said: string): Token[] {
  return said.split(/\s+/).map((w) => {
    if (w.startsWith('~')) return { raw: w.slice(1), filler: true };
    const i = w.indexOf('>');
    if (i > 0) return { raw: w.slice(0, i), filler: false, fix: w.slice(i + 1) };
    return { raw: w, filler: false };
  });
}

/** Plain text of the final result (for the screen-reader announcement). */
export function finalText(ex: DemoExample): string {
  if (ex.rewrite) return [ex.rewrite.title, ...ex.rewrite.lines].filter(Boolean).join(' ');
  return tokenize(ex.said)
    .filter((t) => !t.filler)
    .map((t) => t.fix ?? t.raw)
    .join(' ');
}
