/**
 * Hero demo: hold to talk → HUD + streaming partial words → release → text zaps into the app →
 * cleanup pass strikes fillers and fixes punctuation → optional rewrite mode.
 * Everything is scripted (see src/data/demo-examples.ts). The optional mic only drives the waveform.
 */
import { EXAMPLES, tokenize, finalText, type DemoExample, type Token } from '../data/demo-examples';
import { MicLevels, micErrorMessage } from './mic';

type Phase = 'idle' | 'listening' | 'finishing' | 'zapping' | 'cleaning' | 'done';

const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

function initDemo(demo: HTMLElement) {
  const q = <T extends Element = HTMLElement>(sel: string) => demo.querySelector<T>(sel);
  const raw = {
    screen: q('[data-screen]'),
    hud: q('[data-hud]'),
    hudStatus: q('[data-hud-status]'),
    hudTime: q('[data-hud-time]'),
    hudBarsEl: q('[data-hud-bars]'),
    caption: q('[data-caption]'),
    captionText: q('[data-caption-text]'),
    zapfx: q('[data-zapfx]'),
    talk: q<HTMLButtonElement>('[data-talk]'),
    talkLabel: q('[data-talk-label]'),
    styleLabel: q('[data-style-label]'),
    announcer: q('[data-announce]'),
    micToggle: q<HTMLInputElement>('[data-mic]'),
    micStatus: q('[data-mic-status]'),
  };
  if (
    !raw.screen ||
    !raw.hud ||
    !raw.hudStatus ||
    !raw.hudTime ||
    !raw.hudBarsEl ||
    !raw.caption ||
    !raw.captionText ||
    !raw.zapfx ||
    !raw.talk ||
    !raw.talkLabel ||
    !raw.styleLabel ||
    !raw.announcer ||
    !raw.micToggle ||
    !raw.micStatus
  ) {
    return;
  }
  const screen: HTMLElement = raw.screen;
  const hud: HTMLElement = raw.hud;
  const hudStatus: HTMLElement = raw.hudStatus;
  const hudTime: HTMLElement = raw.hudTime;
  const hudBarsEl: HTMLElement = raw.hudBarsEl;
  const caption: HTMLElement = raw.caption;
  const captionText: HTMLElement = raw.captionText;
  const zapfx: HTMLElement = raw.zapfx;
  const talk: HTMLButtonElement = raw.talk;
  const talkLabel: HTMLElement = raw.talkLabel;
  const styleLabel: HTMLElement = raw.styleLabel;
  const announcer: HTMLElement = raw.announcer;
  const micToggle: HTMLInputElement = raw.micToggle;
  const micStatus: HTMLElement = raw.micStatus;
  const wins = [...demo.querySelectorAll<HTMLElement>('[data-win]')];
  const hudBars = [...hudBarsEl.children] as HTMLElement[];
  const radios = [...demo.querySelectorAll<HTMLInputElement>('input[name="demo-example"]')];
  const zapWord = document.querySelector<HTMLElement>('[data-zap-word]');
  const band = document.querySelector<HTMLCanvasElement>('[data-bgwave]');

  const mic = new MicLevels();
  const micBands = new Float32Array(Math.ceil(hudBars.length / 2));

  let ex: DemoExample = EXAMPLES[0];
  let tokens: Token[] = tokenize(ex.said);
  let phase: Phase = 'idle';
  let run = 0;
  let wordIdx = 0;
  let advanceOnPress = false;
  let timer = 0;
  let tapTimer = 0;
  let lastInputAt = 0;

  // Waveform energy
  let speech = 0; // scripted speech envelope
  let level = 0; // smoothed
  let burst = 0; // zap spike

  const busy = () => phase !== 'idle' && phase !== 'done';
  const activeWin = () => wins.find((w) => w.dataset.win === ex.id) ?? wins[0];
  const target = () => activeWin()?.querySelector<HTMLElement>('[data-target]') ?? null;
  const caret = () => {
    const c = document.createElement('span');
    c.className = 'caret';
    return c;
  };

  // ---------- Scene ----------
  function showExample(next: DemoExample) {
    ex = next;
    tokens = tokenize(ex.said);
    wins.forEach((w) => w.toggleAttribute('data-active', w.dataset.win === ex.id));
    styleLabel.textContent = ex.style;
    radios.forEach((r) => (r.checked = r.value === ex.id));
    target()?.replaceChildren(caret());
  }

  function setHud(state: 'idle' | 'hidden' | 'listening' | 'working' | 'done', status?: string, time?: string) {
    hud.dataset.state = state;
    if (status) hudStatus.textContent = status;
    if (time !== undefined) hudTime.textContent = time;
    if (state !== 'hidden') kick();
  }

  function setTalk(pressed: boolean, label: string) {
    talk.toggleAttribute('data-pressed', pressed);
    talkLabel.textContent = label;
  }

  // ---------- Partial words ----------
  function pushWord(tk: Token) {
    const w = document.createElement('span');
    w.className = tk.filler ? 'w w--filler' : 'w';
    w.textContent = tk.raw.replace(/[,.:?!()]/g, '');
    captionText.append(w, ' ');
    while (captionText.childElementCount > 14 && captionText.firstElementChild) {
      captionText.firstElementChild.nextSibling?.remove(); // its trailing space
      captionText.firstElementChild.remove();
    }
    speech = 0.55 + Math.random() * 0.45;
  }

  async function stream(id: number) {
    while (wordIdx < tokens.length && phase === 'listening' && id === run) {
      const tk = tokens[wordIdx++];
      pushWord(tk);
      const ms = (tk.filler ? 170 : 190 + tk.raw.length * 17) + Math.random() * 60;
      await wait(ms);
    }
  }

  function startTimer() {
    const t0 = performance.now();
    hudTime.textContent = '0:00';
    clearInterval(timer);
    timer = window.setInterval(() => {
      const s = Math.floor((performance.now() - t0) / 1000);
      hudTime.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
    }, 250);
  }

  // ---------- Output rendering ----------
  function renderSpoken(into: HTMLElement): HTMLElement {
    const p = document.createElement('span');
    p.className = 'say';
    tokens.forEach((tk, i) => {
      const s = document.createElement('span');
      s.className = tk.filler ? 'tk tk--filler' : 'tk';
      const sp = i < tokens.length - 1;
      if (sp) s.dataset.sp = '1';
      if (tk.fix) s.dataset.fix = tk.fix;
      s.textContent = tk.raw + (sp ? ' ' : '');
      p.append(s);
    });
    p.append(caret());
    into.replaceChildren(p);
    return p;
  }

  /** Put the blinking caret at the end of the last line of a rewritten block. */
  function withCaret(box: HTMLElement): HTMLElement {
    let lastEl = box.lastElementChild as HTMLElement | null;
    if (lastEl?.tagName === 'UL') lastEl = lastEl.lastElementChild as HTMLElement | null;
    (lastEl ?? box).append(caret());
    return box;
  }

  function renderRewrite(): HTMLElement {
    const rw = ex.rewrite!;
    const box = document.createElement('div');
    box.className = `rw rw-${rw.kind}`;
    if (rw.kind === 'email') {
      rw.lines.forEach((l) => {
        const p = document.createElement('p');
        p.textContent = l;
        box.append(p);
      });
    } else if (rw.kind === 'bullets') {
      if (rw.title) {
        const h = document.createElement('h4');
        h.textContent = rw.title;
        box.append(h);
      }
      const ul = document.createElement('ul');
      rw.lines.forEach((l) => {
        const li = document.createElement('li');
        li.textContent = l;
        ul.append(li);
      });
      box.append(ul);
    } else {
      rw.lines.forEach((l) => {
        const d = document.createElement('div');
        d.textContent = l;
        box.append(d);
      });
    }
    return box;
  }

  function renderFinal() {
    const t = target();
    if (!t) return;
    if (ex.rewrite) {
      t.replaceChildren(withCaret(renderRewrite()));
    } else {
      const p = document.createElement('span');
      p.className = 'say';
      p.textContent = finalText(ex);
      p.append(caret());
      t.replaceChildren(p);
    }
  }

  // ---------- Run ----------
  function finishNow() {
    run++;
    clearInterval(timer);
    clearTimeout(tapTimer);
    renderFinal();
    caption.removeAttribute('data-on');
    caption.classList.remove('is-flying');
    setHud('idle', 'Ready', '181 ms');
    setTalk(false, 'Hold to talk');
    phase = 'done';
    advanceOnPress = true;
  }

  function press() {
    if (phase === 'listening') return;
    clearTimeout(tapTimer);
    if (busy()) finishNow();
    if (advanceOnPress) {
      const i = EXAMPLES.indexOf(ex);
      showExample(EXAMPLES[(i + 1) % EXAMPLES.length]);
    } else {
      target()?.replaceChildren(caret());
    }
    advanceOnPress = false;
    run++;
    phase = 'listening';
    wordIdx = 0;
    captionText.replaceChildren();
    caption.classList.remove('is-flying');
    caption.setAttribute('data-on', '');
    setHud('listening', 'Listening');
    setTalk(true, 'Listening…');
    startTimer();
    speech = 0.5;
    void stream(run);
  }

  async function release() {
    if (phase !== 'listening') return;
    const id = run;
    phase = 'finishing';
    setTalk(false, 'Zapping…');
    // Fast-forward whatever wasn't "said" yet — a quick tap still plays the whole example.
    while (wordIdx < tokens.length) {
      pushWord(tokens[wordIdx++]);
      await wait(38);
      if (id !== run) return;
    }
    clearInterval(timer);
    setHud('working', 'Transcribing');
    await wait(reduceMotion.matches ? 120 : 280);
    if (id !== run) return;

    // ZAP — text lands at the cursor.
    phase = 'zapping';
    const t = target();
    if (!t) return;
    const sr = screen.getBoundingClientRect();
    const cr = (t.querySelector('.caret') ?? t).getBoundingClientRect();
    const capRect = caption.getBoundingClientRect();
    caption.style.setProperty('--fly-y', `${Math.round(cr.top + cr.height / 2 - (capRect.top + capRect.height / 2))}px`);
    caption.classList.add('is-flying');
    caption.removeAttribute('data-on');
    const said = renderSpoken(t);
    said.classList.add('is-zapping');
    zapfx.style.left = `${cr.left - sr.left + 6}px`;
    zapfx.style.top = `${cr.top - sr.top + cr.height / 2}px`;
    zapfx.classList.remove('is-on');
    zapWord?.classList.remove('is-zapped');
    // Single reflow to restart both CSS keyframe animations together.
    void zapfx.offsetWidth;
    zapfx.classList.add('is-on');
    zapWord?.classList.add('is-zapped');
    burst = 1;
    kick();
    await wait(reduceMotion.matches ? 250 : 520);
    if (id !== run) return;

    // Cleanup pass: strike fillers & self-corrections, then fix the rest.
    phase = 'cleaning';
    setHud('working', 'Cleaning up');
    const spans = [...said.querySelectorAll<HTMLElement>('.tk')];
    const fillers = spans.filter((s) => s.classList.contains('tk--filler'));
    for (const s of fillers) {
      s.classList.add('is-struck');
      await wait(reduceMotion.matches ? 0 : 85);
      if (id !== run) return;
    }
    await wait(reduceMotion.matches ? 700 : 480);
    if (id !== run) return;
    // Batch all width reads before writing max-width to avoid interleaved layout thrash.
    const widths = fillers.map((s) => s.offsetWidth);
    fillers.forEach((s, idx) => (s.style.maxWidth = `${widths[idx]}px`));
    void said.offsetWidth;
    fillers.forEach((s) => s.classList.add('is-gone'));
    await wait(reduceMotion.matches ? 0 : 320);
    if (id !== run) return;
    fillers.forEach((s) => s.remove());
    for (const s of spans) {
      if (!s.dataset.fix) continue;
      s.textContent = s.dataset.fix + (s.dataset.sp ? ' ' : '');
      s.classList.add('is-fixed');
      await wait(reduceMotion.matches ? 0 : 55);
      if (id !== run) return;
    }
    // The last kept word shouldn't carry a dangling space before the caret.
    const kept = said.querySelectorAll<HTMLElement>('.tk');
    const last = kept[kept.length - 1];
    if (last && last.textContent) last.textContent = last.textContent.replace(/\s+$/, '');

    if (ex.rewrite) {
      await wait(reduceMotion.matches ? 500 : 650);
      if (id !== run) return;
      setHud('working', ex.style.replace(/ \(.*\)$/, ''));
      await wait(reduceMotion.matches ? 150 : 360);
      if (id !== run) return;
      t.replaceChildren(withCaret(renderRewrite()));
    }

    setHud('done', 'Typed ✓', '181 ms');
    announcer.textContent = `Sayzap typed: ${finalText(ex)}`;
    phase = 'done';
    advanceOnPress = true;
    setTalk(false, 'Hold to talk');
    await wait(1600);
    if (id !== run) return;
    setHud('idle', 'Ready', '181 ms');
  }

  // ---------- Input ----------
  talk.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    lastInputAt = performance.now();
    try {
      talk.setPointerCapture(e.pointerId);
    } catch {
      /* not capturable — fine */
    }
    press();
  });
  const up = () => {
    lastInputAt = performance.now();
    void release();
  };
  talk.addEventListener('pointerup', up);
  talk.addEventListener('pointercancel', up);
  talk.addEventListener('lostpointercapture', up);
  talk.addEventListener('contextmenu', (e) => e.preventDefault());
  talk.addEventListener('keydown', (e) => {
    if (e.key !== ' ' && e.key !== 'Enter') return;
    e.preventDefault();
    if (e.repeat) return;
    lastInputAt = performance.now();
    press();
    // Enter is a "tap": play the whole example.
    if (e.key === 'Enter') {
      const tapRun = run;
      clearTimeout(tapTimer);
      tapTimer = window.setTimeout(() => {
        if (tapRun === run) void release();
      }, 650);
    }
  });
  talk.addEventListener('keyup', (e) => {
    if (e.key !== ' ') return;
    e.preventDefault();
    lastInputAt = performance.now();
    void release();
  });
  talk.addEventListener('blur', () => void release());
  // Assistive tech often sends a bare click (no pointer/key events): treat it as a tap.
  talk.addEventListener('click', (e) => {
    e.preventDefault();
    if (performance.now() - lastInputAt < 400) return;
    press();
    const tapRun = run;
    clearTimeout(tapTimer);
    tapTimer = window.setTimeout(() => {
      if (tapRun === run) void release();
    }, 650);
  });

  radios.forEach((r) =>
    r.addEventListener('change', () => {
      const next = EXAMPLES.find((x) => x.id === r.value);
      if (!next) return;
      if (busy()) finishNow();
      run++;
      phase = 'idle';
      advanceOnPress = false;
      setHud('idle', 'Ready', '181 ms');
      caption.removeAttribute('data-on');
      showExample(next);
    }),
  );

  // ---------- Mic ----------
  micToggle.addEventListener('change', async () => {
    if (micToggle.checked) {
      micStatus.textContent = 'Asking for mic access…';
      try {
        await mic.start();
        if (!micToggle.checked || document.hidden) {
          // Switched off (or tab hidden) while the permission prompt was open.
          mic.stop();
          micToggle.checked = false;
          micStatus.textContent = 'Mic off.';
          return;
        }
        micStatus.textContent = 'Mic on — talk and watch the waves.';
        talk.setAttribute('data-live', '');
        kick();
      } catch (err) {
        micToggle.checked = false;
        micStatus.textContent = micErrorMessage(err);
      }
    } else {
      mic.stop();
      talk.removeAttribute('data-live');
      micStatus.textContent = 'Mic off.';
    }
  });
  // Release the microphone whenever the page is hidden or left — never keep it live in the background.
  const releaseMic = (why: string) => {
    if (!mic.active) return;
    mic.stop();
    micToggle.checked = false;
    talk.removeAttribute('data-live');
    micStatus.textContent = why;
  };
  window.addEventListener('pagehide', () => releaseMic('Mic off.'));
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) releaseMic('Mic switched off while this tab was in the background.');
  });

  // ---------- Waveforms (HUD bars + the hero sound band) ----------
  const bg = band ? new SoundBand(band) : null;
  let demoVisible = true;
  let bandVisible = true;
  let raf = 0;
  let last = 0;
  const hudOn = () => hud.dataset.state !== 'hidden';
  const animate = () => !reduceMotion.matches || mic.active;
  const shouldRun = () => !document.hidden && animate() && ((demoVisible && hudOn()) || bandVisible || mic.active);

  function noise(i: number, t: number) {
    return 0.5 + 0.5 * Math.sin(t * 0.013 + i * 1.7) * Math.sin(t * 0.0071 + i * 0.93);
  }

  function frame(now: number) {
    raf = 0;
    const dt = Math.min(64, now - (last || now));
    last = now;
    let tgt: number;
    if (mic.active) {
      tgt = mic.level();
      mic.bands(micBands);
    } else {
      speech *= Math.pow(0.945, dt / 16); // syllable-ish decay between words
      tgt = phase === 'listening' || phase === 'finishing' ? Math.max(0.16, speech) : 0.05;
    }
    burst *= Math.pow(0.93, dt / 16);
    level += (tgt - level) * (1 - Math.pow(0.72, dt / 16));
    const energy = Math.min(1, level + burst * 0.85);

    if (demoVisible && hudOn()) {
      const n = hudBars.length;
      const mid = (n - 1) / 2;
      const state = hud.dataset.state;
      const working = state === 'working' || state === 'done';
      const idle = state === 'idle';
      for (let i = 0; i < n; i++) {
        const c = 1 - Math.abs(i - mid) / mid;
        let v: number;
        if (idle && !mic.active) {
          v = 0.14 + 0.18 * c * (0.5 + 0.5 * Math.sin(now * 0.0028 + i * 0.48));
        } else if (working && !mic.active) {
          // a travelling shimmer while it "thinks"
          v = 0.18 + 0.35 * Math.max(0, Math.sin(now * 0.012 - i * 0.55));
        } else if (mic.active) {
          v = 0.12 + micBands[Math.min(micBands.length - 1, Math.round(Math.abs(i - mid)))] * 1.1;
        } else {
          v = energy * (0.35 + 0.65 * Math.pow(c, 0.8)) * (0.4 + 0.6 * noise(i, now));
        }
        hudBars[i].style.transform = `scaleY(${Math.max(0.1, Math.min(1, v)).toFixed(3)})`;
      }
    }
    if (talk.hasAttribute('data-pressed') || mic.active) talk.style.setProperty('--lvl', energy.toFixed(3));
    if (bandVisible) bg?.draw(now, energy);
    if (shouldRun()) raf = requestAnimationFrame(frame);
  }

  function kick() {
    if (!animate()) {
      staticFrame();
      return;
    }
    if (!raf && shouldRun()) {
      last = 0;
      raf = requestAnimationFrame(frame);
    }
  }

  function staticFrame() {
    // Reduced motion: a calm, fixed waveform shape — no continuous animation.
    const n = hudBars.length;
    const mid = (n - 1) / 2;
    hudBars.forEach((b, i) => {
      const c = 1 - Math.abs(i - mid) / mid;
      b.style.transform = `scaleY(${(0.25 + 0.55 * c * (0.6 + 0.4 * Math.sin(i * 1.9) ** 2)).toFixed(3)})`;
    });
    bg?.draw(0, 0.25, true);
  }

  new IntersectionObserver(([e]) => {
    demoVisible = e.isIntersecting;
    kick();
  }).observe(demo);

  if (band) {
    new IntersectionObserver(([e]) => {
      bandVisible = e.isIntersecting;
      kick();
    }).observe(band);
    new ResizeObserver(([entry]) => {
      bg?.resize(entry.contentRect.width, entry.contentRect.height);
      if (!raf && bandVisible) bg?.draw(performance.now(), level, !animate());
    }).observe(band);
  }
  document.addEventListener('visibilitychange', kick);
  reduceMotion.addEventListener('change', kick);
  kick();
}

/** The full-width sound band under the hero: rounded bars in the Volt → Pop → Zap gradient. */
class SoundBand {
  private ctx: CanvasRenderingContext2D | null;
  private w = 0;
  private h = 0;
  private dpr = 1;
  private grad: CanvasGradient | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext('2d');
  }

  resize(cssWidth: number, cssHeight: number) {
    if (!this.ctx || cssWidth <= 0 || cssHeight <= 0) return;
    this.dpr = Math.min(2, window.devicePixelRatio || 1);
    this.w = Math.max(1, Math.round(cssWidth * this.dpr));
    this.h = Math.max(1, Math.round(cssHeight * this.dpr));
    this.canvas.width = this.w;
    this.canvas.height = this.h;
    this.grad = this.ctx.createLinearGradient(0, 0, this.w, 0);
    this.grad.addColorStop(0, '#7C5CFF');
    this.grad.addColorStop(0.55, '#FF4D8D');
    this.grad.addColorStop(1, '#FFD23F');
  }

  draw(t: number, energy: number, still = false) {
    const { ctx, w, h, dpr } = this;
    if (!ctx || !this.grad || w <= 0 || h <= 0) return;
    ctx.clearRect(0, 0, w, h);
    const bw = 6 * dpr;
    const step = bw + 7 * dpr;
    const n = Math.ceil(w / step) + 1;
    const mid = h / 2;
    const maxA = mid - 2 * dpr;
    ctx.fillStyle = this.grad;
    ctx.beginPath();
    for (let i = 0; i < n; i++) {
      const p = i / n;
      const env = 0.45 + 0.55 * Math.sin(Math.PI * p);
      const wob = still
        ? 0.5 + 0.5 * Math.sin(p * 37) * Math.cos(p * 11)
        : 0.5 + 0.5 * Math.sin(t * 0.0021 + p * 17) * Math.cos(t * 0.0013 - p * 9.3);
      const idle = still ? 0.14 : 0.08 + 0.06 * Math.sin(t * 0.0016 + p * 12.6);
      const a = Math.max(2 * dpr, maxA * Math.min(1, idle + 1.7 * energy * (0.3 + 0.7 * wob) * env));
      const x = i * step;
      if (typeof ctx.roundRect === 'function') ctx.roundRect(x, mid - a, bw, a * 2, bw / 2);
      else ctx.rect(x, mid - a, bw, a * 2);
    }
    ctx.fill();
  }
}

// Boot last: SoundBand (a class) must be initialized before initDemo uses it.
const demoRoot = document.querySelector<HTMLElement>('[data-demo]');
if (demoRoot) initDemo(demoRoot);
