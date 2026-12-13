//! The floating HUD: a pill with a live waveform while you talk, then a quick status.
//! It's an overlay — transparent, above every app, never focused, clicks pass through.

use std::sync::{Arc, LazyLock, Mutex};

use rune::{Color, Cx, El, Live, LiveText, TextStyle, col, el, icon, row, text};

use crate::ui::brand::{BOLT_FILLED, I_CHECK, I_LOCK, I_X};

/// The overlay window; the pill is centred in it, and the spare transparent room holds its shadow.
pub const SIZE: (f32, f32) = (540.0, 118.0);
const BARS: usize = 32;
const BAR_W: f32 = 3.0;
const BAR_GAP: f32 = 2.5;
const WAVE_H: f32 = 30.0;

const BAR_KEYS: [&str; BARS] = [
    "bar0", "bar1", "bar2", "bar3", "bar4", "bar5", "bar6", "bar7",
    "bar8", "bar9", "bar10", "bar11", "bar12", "bar13", "bar14", "bar15",
    "bar16", "bar17", "bar18", "bar19", "bar20", "bar21", "bar22", "bar23",
    "bar24", "bar25", "bar26", "bar27", "bar28", "bar29", "bar30", "bar31",
];

struct HudColors {
    ink: Color,
    fg: Color,
    muted: Color,
    volt: Color,
    volt_bright: Color,
    volt_soft: Color,
    pop: Color,
    zap: Color,
    mint: Color,
    mint_ink: Color,
    tangerine: Color,
    tangerine_ink: Color,
    gradient: [Color; BARS],
}

static COLORS: LazyLock<HudColors> = LazyLock::new(|| {
    let hex = |s: &str| rune::color::hex(s).unwrap_or(Color::BLACK);
    let volt = hex("#7C5CFF");
    let volt_wave = hex("#8B6BFF");
    let pop = hex("#FF4D8D");
    let zap = hex("#FFD23F");
    let mut gradient = [Color::BLACK; BARS];
    for (i, slot) in gradient.iter_mut().enumerate() {
        let t = i as f32 / (BARS - 1) as f32;
        *slot = if t < 0.55 { volt_wave.mix(pop, t / 0.55) } else { pop.mix(zap, (t - 0.55) / 0.45) };
    }
    HudColors {
        ink: hex("#12101B").alpha(0.96),
        fg: hex("#F7F5FC"),
        muted: hex("#B8B1C9"),
        volt,
        volt_bright: hex("#9B82FF"),
        volt_soft: hex("#C5B6FF"),
        pop,
        zap,
        mint: hex("#2EE6A6"),
        mint_ink: hex("#072C20"),
        tangerine: hex("#FF8A3D"),
        tangerine_ink: hex("#2E1202"),
        gradient,
    }
});

struct WaveRing {
    buf: [f32; BARS],
    /// Index of the oldest bar (next slot to overwrite).
    head: usize,
    all_zero: bool,
}

/// Waveform bars shared with the microphone thread, which pushes a level every 20 ms. Each bar's
/// rect is a `Live` value, so the HUD redraws without re-running its view.
pub struct Waveform {
    bars: [Live<[f32; 4]>; BARS],
    ring: Mutex<WaveRing>,
}

impl Waveform {
    pub fn new() -> Arc<Self> {
        let bars = std::array::from_fn(|i| Live::new(rect(i, 0.0)));
        Arc::new(Self {
            bars,
            ring: Mutex::new(WaveRing { buf: [0.0; BARS], head: 0, all_zero: true }),
        })
    }

    pub fn push(&self, level: f32) {
        let mut r = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        // A little lift so quiet speech still moves the bars.
        let lifted = (level * 1.38).powf(1.32).clamp(0.0, 1.0);
        if lifted == 0.0 && r.all_zero {
            return;
        }
        let h = r.head;
        r.buf[h] = lifted;
        r.head = (h + 1) % BARS;
        let mut all_zero = true;
        for i in 0..BARS {
            let v = r.buf[(r.head + i) % BARS];
            if v != 0.0 {
                all_zero = false;
            }
            self.bars[i].set(rect(i, v));
        }
        r.all_zero = all_zero;
    }

    pub fn reset(&self) {
        let mut r = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        if r.all_zero {
            return;
        }
        r.buf = [0.0; BARS];
        r.head = 0;
        r.all_zero = true;
        for i in 0..BARS {
            self.bars[i].set(rect(i, 0.0));
        }
    }

    pub fn width() -> f32 {
        BARS as f32 * (BAR_W + BAR_GAP) - BAR_GAP
    }
}

fn rect(i: usize, level: f32) -> [f32; 4] {
    let h = 3.5 + level * (WAVE_H - 3.5);
    [i as f32 * (BAR_W + BAR_GAP), (WAVE_H - h) / 2.0, BAR_W, h]
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Hidden,
    Listening,
    Working(String),
    Done(String),
    Error(String),
}

pub struct Hud {
    pub phase: Phase,
    pub partial: String,
    pub style: Option<String>,
    pub locked: bool,
    pub wave: Arc<Waveform>,
    pub elapsed: LiveText,
    /// Synthesize speech-like levels from the clock (website demo and headless renders).
    pub demo: bool,
    last_demo_secs: Option<u64>,
}

impl Hud {
    pub fn new(wave: Arc<Waveform>, elapsed: LiveText) -> Self {
        Self {
            phase: Phase::Hidden,
            partial: String::new(),
            style: None,
            locked: false,
            wave,
            elapsed,
            demo: false,
            last_demo_secs: None,
        }
    }

    pub fn preview() -> Self {
        let mut h = Hud::new(Waveform::new(), LiveText::new("0:04"));
        h.demo = true;
        h.phase = Phase::Listening;
        h.partial = "so I was thinking we should move the launch to Tuesday".into();
        h.style = Some("Chat message".into());
        h
    }
}

fn chip_tint(style: &str) -> Color {
    let p = &*COLORS;
    match style {
        "Chat message" => p.mint,
        "Email" => p.pop,
        "Notes" => p.tangerine,
        "Code comment" => p.zap,
        _ => p.volt_bright,
    }
}

fn waveform(h: &Hud) -> El {
    let wave_id = Arc::as_ptr(&h.wave) as usize;
    rune::memo("wave", wave_id, || {
        let grad = &COLORS.gradient;
        let mut w = el().key("wave").size(Waveform::width(), WAVE_H).role("img").label("Microphone level");
        for i in 0..BARS {
            w = w.child(
                el().key(BAR_KEYS[i])
                    .absolute(0.0, 0.0)
                    .size(BAR_W, 3.5)
                    .radius(BAR_W / 2.0)
                    .fill(grad[i])
                    .live_rect(&h.wave.bars[i])
                    .a11y_hidden(),
            );
        }
        w
    })
}

const LABEL: TextStyle = TextStyle::new(13.5, 650.0);
const MONO: TextStyle = TextStyle::new(12.0, 550.0).family(rune::Family::Mono);
const PARTIAL: TextStyle = TextStyle::new(13.5, 450.0);

pub fn view(h: &Hud, _cx: &mut Cx<Hud>) -> El {
    pill(h)
}

/// The HUD's whole tree. It reads nothing from the context, so the website demo reel can place
/// the very same pill inside its own scene.
pub fn pill(h: &Hud) -> El {
    let p = &*COLORS;
    let style_chip = |s: &String| {
        let tint = chip_tint(s);
        el().key("style-chip")
            .h(22.0)
            .px(9.0)
            .center()
            .radius(11.0)
            .fill(tint.alpha(0.16))
            .border(1.0, tint.alpha(0.32))
            .child(text(s.clone()).key("style-label").font(TextStyle::new(11.0, 650.0)).color(tint.mix(Color::WHITE, 0.35)))
    };

    let (border_tint, glow_tint) = match &h.phase {
        Phase::Listening => (p.volt_bright.alpha(0.34), p.volt.alpha(0.24)),
        Phase::Working(_) => (p.zap.alpha(0.36), p.zap.alpha(0.18)),
        Phase::Done(_) => (p.mint.alpha(0.42), p.mint.alpha(0.18)),
        Phase::Error(_) => (p.tangerine.alpha(0.46), p.tangerine.alpha(0.20)),
        Phase::Hidden => (Color::TRANSPARENT, Color::TRANSPARENT),
    };

    // While listening with a live preview, the words get a line of their own under the waveform
    // so a whole phrase stays readable.
    let two_line = h.phase == Phase::Listening && !h.partial.is_empty();
    let content: El = match &h.phase {
        Phase::Hidden => return el().key("hud-empty").w_full().h_full(),
        Phase::Listening => {
            let dot = el().key("rec-dot-wrap").size(18.0, 18.0).center().a11y_hidden()
                .child(
                    el().key("rec-halo")
                        .absolute(0.0, 0.0)
                        .size(18.0, 18.0)
                        .radius(9.0)
                        .fill(p.pop.alpha(0.30))
                        .looping(rune::LoopSpec::opacity(1.2, 0.0, 0.20, 0.70)),
                )
                .child(
                    el().key("rec-dot")
                        .size(9.0, 9.0)
                        .radius(4.5)
                        .fill(p.pop)
                        .looping(rune::LoopSpec::opacity(1.2, 0.0, 0.85, 1.0)),
                );
            let top = row().key("listening").gap(10.0).center_y().w_full().min_w(0.0)
                .child(dot)
                .child(waveform(h))
                .child(if two_line {
                    el().key("gap").grow(1.0)
                } else {
                    text("Listening…").key("hint").grow(1.0).shrink().min_w(0.0).truncate().font(PARTIAL).color(p.muted)
                })
                .children(h.locked.then(|| {
                    el().key("lock-pill")
                        .role("img")
                        .label("Hands-free locked")
                        .size(22.0, 22.0)
                        .radius(11.0)
                        .center()
                        .fill(p.volt_bright.alpha(0.20))
                        .child(icon(&I_LOCK, 12.0).color(p.volt_soft).a11y_hidden())
                }))
                .children(h.style.as_ref().map(style_chip))
                .child(text("0:00").key("elapsed").live_text(&h.elapsed).min_w(42.0).align(rune::Align::End).font(MONO).color(p.muted));
            if two_line {
                col().key("listening-lines").gap(8.0).w_full().min_w(0.0)
                    .child(top)
                    .child(el().key("partial-rule").h(1.0).w_full().fill(Color::WHITE.alpha(0.08)).a11y_hidden())
                    .child(text(h.partial.clone()).key("partial").w_full().min_w(0.0).truncate_head().font(PARTIAL).color(p.fg).live_region(rune::LiveRegion::Polite))
            } else {
                top
            }
        }
        Phase::Working(label) => row().key("working").gap(10.0).center_y().min_w(0.0)
            .child(
                el().key("spin")
                    .size(26.0, 26.0)
                    .radius(13.0)
                    .center()
                    .fill(p.zap.alpha(0.18))
                    .border(1.0, p.zap.alpha(0.38))
                    .child(icon(&BOLT_FILLED, 14.0).color(p.zap))
                    .looping(rune::LoopSpec::opacity(0.85, 0.0, 0.78, 1.0))
                    .a11y_hidden(),
            )
            .child(text(label.clone()).key("working-label").shrink().min_w(0.0).truncate().font(LABEL).color(p.fg).live_region(rune::LiveRegion::Polite))
            .children(h.style.as_ref().map(style_chip)),
        Phase::Done(label) => row().key("done").gap(10.0).center_y().min_w(0.0)
            .child(
                el().key("ok")
                    .size(24.0, 24.0)
                    .radius(12.0)
                    .center()
                    .fill(p.mint)
                    .child(icon(&I_CHECK, 14.0).color(p.mint_ink))
                    .a11y_hidden(),
            )
            .child(text(label.clone()).key("done-label").shrink().min_w(0.0).truncate().font(LABEL).color(p.fg).live_region(rune::LiveRegion::Polite)),
        Phase::Error(label) => row().key("error").gap(10.0).center_y().min_w(0.0)
            .child(
                el().key("err")
                    .size(24.0, 24.0)
                    .radius(12.0)
                    .center()
                    .fill(p.tangerine)
                    .child(icon(&I_X, 12.0).color(p.tangerine_ink))
                    .a11y_hidden(),
            )
            .child(text(label.clone()).key("error-label").shrink().min_w(0.0).truncate().font(LABEL).color(p.fg).live_region(rune::LiveRegion::Polite)),
    };

    let max_w = SIZE.0 - 40.0;
    let radius = if two_line { 22.0 } else { 25.0 };
    let accent_strip = (h.phase == Phase::Listening).then(|| {
        el().key("hud-accent")
            .absolute(0.0, 0.0)
            .w_full()
            .h(2.0)
            .linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [(0.0, p.volt), (0.55, p.pop), (1.0, p.zap)],
            )
            .a11y_hidden()
    });

    col().key("hud").role("status").label("Sayzap").w_full().h_full().center().child(
        row().key("pill")
            .min_h(50.0)
            .py(if two_line { 12.0 } else { 0.0 })
            .max_w(max_w)
            .w_fit()
            .min_w(if h.phase == Phase::Listening { max_w } else { 0.0 })
            .px(if two_line { 18.0 } else { 16.0 })
            .gap(12.0)
            .center_y()
            .radius(radius)
            .clip_rounded(radius)
            .fill(p.ink)
            .border(1.0, border_tint)
            .shadow(10.0, 28.0, Color::BLACK.alpha(0.36).mix(glow_tint, 0.25))
            .motion(rune::tok::motion::SNAPPY)
            .children(accent_strip)
            .child(content),
    )
}

/// Headless/website preview: speech-like levels from the virtual clock.
pub fn demo_poll(h: &mut Hud, t: f64, tx: &mut rune::Tx) -> bool {
    if !h.demo || h.phase != Phase::Listening {
        return false;
    }
    let t_f32 = t as f32;
    // Syllable-rate wobble under a phrase-rate envelope, with short pauses.
    let phrase = ((t_f32 * 0.9).sin() * 0.5 + 0.5).powf(0.6);
    let syll = ((t_f32 * 11.0).sin() * 0.5 + 0.5) * ((t_f32 * 5.3 + 1.0).sin() * 0.35 + 0.65);
    let pause = if (t_f32 % 3.2) > 2.75 { 0.08 } else { 1.0 };
    h.wave.push((phrase * syll * pause * 0.95).clamp(0.0, 1.0));
    let secs = t.max(0.0) as u64;
    if h.last_demo_secs != Some(secs) {
        h.last_demo_secs = Some(secs);
        h.elapsed.set(format!("{}:{:02}", secs / 60, secs % 60));
    }
    tx.wake_after(std::time::Duration::from_millis(20));
    // Only Live rects and LiveText mutated; no full view rebuild required.
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_bars_follow_levels() {
        let w = Waveform::new();
        for _ in 0..BARS {
            w.push(1.0);
        }
        let last = w.bars[BARS - 1].get();
        assert!(last[3] > WAVE_H * 0.9, "{last:?}");
        assert!((last[1] + last[3] / 2.0 - WAVE_H / 2.0).abs() < 0.01, "bars stay centred");
        w.reset();
        assert!(w.bars[0].get()[3] <= 3.55);
    }

    #[test]
    fn gradient_runs_volt_to_zap() {
        let a = COLORS.gradient[0];
        let b = COLORS.gradient[BARS - 1];
        assert!(a.b > a.g, "starts violet");
        assert!(b.r > b.b && b.g > b.b, "ends yellow");
    }
}
