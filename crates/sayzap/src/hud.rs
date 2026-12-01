//! The floating HUD: a pill with a live waveform while you talk, then a quick status.
//! It's an overlay — transparent, above every app, never focused, clicks pass through.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rune::{Color, Cx, El, Live, LiveText, TextStyle, col, el, icon, row, text};

use crate::ui::brand::{BOLT_FILLED, I_CHECK, I_LOCK, I_X};

/// The overlay window; the pill is centred in it, and the spare transparent room holds its shadow.
pub const SIZE: (f32, f32) = (520.0, 112.0);
const BARS: usize = 28;
const BAR_W: f32 = 3.0;
const BAR_GAP: f32 = 2.6;
const WAVE_H: f32 = 30.0;

/// Waveform bars shared with the microphone thread, which pushes a level every 20 ms. Each bar's
/// rect is a `Live` value, so the HUD redraws without re-running its view.
pub struct Waveform {
    bars: Vec<Live<[f32; 4]>>,
    levels: Mutex<VecDeque<f32>>,
}

impl Waveform {
    pub fn new() -> Arc<Self> {
        let bars = (0..BARS).map(|i| Live::new(rect(i, 0.0))).collect();
        Arc::new(Self { bars, levels: Mutex::new(VecDeque::from(vec![0.0; BARS])) })
    }

    pub fn push(&self, level: f32) {
        let mut levels = self.levels.lock().unwrap_or_else(|e| e.into_inner());
        levels.pop_front();
        // A little lift so quiet speech still moves the bars.
        levels.push_back((level * 1.35).powf(1.4).clamp(0.0, 1.0));
        for (i, l) in levels.iter().enumerate() {
            self.bars[i].set(rect(i, *l));
        }
    }

    pub fn reset(&self) {
        let mut levels = self.levels.lock().unwrap_or_else(|e| e.into_inner());
        for (i, l) in levels.iter_mut().enumerate() {
            *l = 0.0;
            self.bars[i].set(rect(i, 0.0));
        }
    }

    pub fn width() -> f32 {
        BARS as f32 * (BAR_W + BAR_GAP) - BAR_GAP
    }
}

fn rect(i: usize, level: f32) -> [f32; 4] {
    let h = 3.0 + level * (WAVE_H - 3.0);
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
    /// Free-plan seconds left when it's under a minute.
    pub limit_left: Option<u64>,
    /// Synthesize speech-like levels from the clock (website demo and headless renders).
    pub demo: bool,
}

impl Hud {
    pub fn new(wave: Arc<Waveform>, elapsed: LiveText) -> Self {
        Self { phase: Phase::Hidden, partial: String::new(), style: None, locked: false, wave, elapsed, limit_left: None, demo: false }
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

fn c(hex: &str) -> Color {
    rune::color::hex(hex).unwrap_or(Color::BLACK)
}

fn gradient_at(t: f32) -> Color {
    let (volt, pop, zap) = (c("#8C6CFF"), c("#FF4D8D"), c("#FFD23F"));
    if t < 0.55 { volt.mix(pop, t / 0.55) } else { pop.mix(zap, (t - 0.55) / 0.45) }
}

fn waveform(h: &Hud) -> El {
    let mut w = el().key("wave").size(Waveform::width(), WAVE_H).role("img").label("Microphone level");
    for i in 0..BARS {
        w = w.child(el().key(format!("bar{i}")).absolute(0.0, 0.0).size(BAR_W, 3.0).radius(BAR_W / 2.0).fill(gradient_at(i as f32 / (BARS - 1) as f32)).live_rect(&h.wave.bars[i]).a11y_hidden());
    }
    w
}

const LABEL: TextStyle = TextStyle::new(13.0, 600.0);
const MONO: TextStyle = TextStyle::new(12.0, 500.0).family(rune::Family::Mono);
const PARTIAL: TextStyle = TextStyle::new(13.0, 450.0);

pub fn view(h: &Hud, _cx: &mut Cx<Hud>) -> El {
    pill(h)
}

/// The HUD's whole tree. It reads nothing from the context, so the website demo reel can place
/// the very same pill inside its own scene.
pub fn pill(h: &Hud) -> El {
    let ink = c("#15131C").alpha(0.94);
    let fg = c("#F6F3FB");
    let muted = c("#B9B2C8");
    let style_chip = |s: &String| {
        el().key("style-chip").h(22.0).px(8.0).center().radius(11.0).fill(Color::WHITE.alpha(0.10))
            .child(text(s.clone()).key("style-label").font(TextStyle::new(11.0, 600.0)).color(muted))
    };
    // While listening with a live preview, the words get a line of their own under the waveform
    // so a whole phrase stays readable.
    let two_line = h.phase == Phase::Listening && !h.partial.is_empty();
    let content: El = match &h.phase {
        Phase::Hidden => return el().key("hud-empty").w_full().h_full(),
        Phase::Listening => {
            let dot = el().key("rec-dot").size(10.0, 10.0).radius(5.0).fill(c("#FF4D8D"))
                .looping(rune::LoopSpec::opacity(1.1, 0.0, 0.35, 1.0))
                .a11y_hidden();
            let top = row().key("listening").gap(12.0).center_y().w_full().min_w(0.0)
                .child(dot)
                .child(waveform(h))
                .child(if two_line {
                    el().key("gap").grow(1.0)
                } else {
                    text("Listening…").key("hint").grow(1.0).shrink().min_w(0.0).truncate().font(PARTIAL).color(muted)
                })
                .children(h.locked.then(|| icon(&I_LOCK, 14.0).color(muted)))
                .children(h.limit_left.map(|s| text(format!("{s}s left")).key("limit").font(MONO).color(c("#FF8A3D"))))
                .children(h.style.as_ref().map(style_chip))
                .child(text("0:00").key("elapsed").live_text(&h.elapsed).w(38.0).align(rune::Align::End).font(MONO).color(muted));
            if two_line {
                col().key("listening-lines").gap(7.0).w_full().min_w(0.0)
                    .child(top)
                    .child(text(h.partial.clone()).key("partial").w_full().min_w(0.0).truncate_head().font(PARTIAL).color(fg).live_region(rune::LiveRegion::Polite))
            } else {
                top
            }
        }
        Phase::Working(label) => row().key("working").gap(12.0).center_y()
            .child(el().key("spin").size(18.0, 18.0).center().child(icon(&BOLT_FILLED, 16.0).color(c("#FFD23F"))).looping(rune::LoopSpec::opacity(0.7, 0.0, 0.4, 1.0)).a11y_hidden())
            .child(text(label.clone()).key("working-label").font(LABEL).color(fg))
            .children(h.style.as_ref().map(style_chip)),
        Phase::Done(label) => row().key("done").gap(10.0).center_y()
            .child(el().key("ok").size(22.0, 22.0).radius(11.0).center().fill(c("#2EE6A6")).child(icon(&I_CHECK, 14.0).color(c("#0B3B2C"))).a11y_hidden())
            .child(text(label.clone()).key("done-label").font(LABEL).color(fg)),
        Phase::Error(label) => row().key("error").gap(10.0).center_y()
            .child(el().key("err").size(22.0, 22.0).radius(11.0).center().fill(c("#FF8A3D")).child(icon(&I_X, 12.0).color(c("#3A1A06"))).a11y_hidden())
            .child(text(label.clone()).key("error-label").shrink().truncate().font(LABEL).color(fg)),
    };
    let max_w = SIZE.0 - 40.0;
    col().key("hud").role("status").label("Sayzap").w_full().h_full().center().child(
        row().key("pill")
            .min_h(48.0)
            .py(if two_line { 11.0 } else { 0.0 })
            .max_w(max_w)
            .w_fit()
            .min_w(if h.phase == Phase::Listening { max_w } else { 0.0 })
            .px(if two_line { 18.0 } else { 16.0 })
            .gap(12.0)
            .center_y()
            .radius(24.0)
            .fill(ink)
            .border(1.0, Color::WHITE.alpha(0.09))
            .shadow(8.0, 24.0, Color::BLACK.alpha(0.32))
            .motion(rune::tok::motion::SNAPPY)
            .child(content),
    )
}

/// Headless/website preview: speech-like levels from the virtual clock.
pub fn demo_poll(h: &mut Hud, t: f64, tx: &mut rune::Tx) -> bool {
    if !h.demo {
        return false;
    }
    let t = t as f32;
    // Syllable-rate wobble under a phrase-rate envelope, with short pauses.
    let phrase = ((t * 0.9).sin() * 0.5 + 0.5).powf(0.6);
    let syll = ((t * 11.0).sin() * 0.5 + 0.5) * ((t * 5.3 + 1.0).sin() * 0.35 + 0.65);
    let pause = if (t % 3.2) > 2.75 { 0.08 } else { 1.0 };
    h.wave.push((phrase * syll * pause * 0.95).clamp(0.0, 1.0));
    let secs = t as u64;
    h.elapsed.set(format!("{}:{:02}", secs / 60, secs % 60));
    tx.wake_after(std::time::Duration::from_millis(20));
    true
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
        assert!(w.bars[0].get()[3] <= 3.01);
    }

    #[test]
    fn gradient_runs_volt_to_zap() {
        let a = gradient_at(0.0);
        let b = gradient_at(1.0);
        assert!(a.b > a.g, "starts violet");
        assert!(b.r > b.b && b.g > b.b, "ends yellow");
    }
}
