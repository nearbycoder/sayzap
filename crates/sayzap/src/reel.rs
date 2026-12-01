//! The website's demo reel: the real HUD pill ([`hud::pill`]) over a stand-in chat window,
//! replaying one real dictation — its microphone levels, the streaming partials as they arrived,
//! and the final text — at the speed it actually ran. Rendered headlessly by Rune (tooling builds):
//!
//! ```text
//! sayzap --demo-reel --video reel.mov --duration 9.4 --size 800x450 --scale 2
//! ```
//!
//! The take: macOS `say` (Samantha, 195 wpm) saying "Um, hey Maya, let's push the launch to
//! Tuesday, no wait, Wednesday. Can you tell the team?" (5.8 s), streamed in real time through the
//! release engine on an Apple M5 Max by `sayzap-eval`: Whisper large-v3-turbo partials, the final
//! transcript 181 ms after the key came up, then tidy + Qwen3.5-2B "Chat message" in 118 ms.

use rune::{AppSpec, Color, Cx, El, LiveText, TextStyle, Tx, col, el, row, text};

use crate::hud::{self, Hud, Phase, Waveform};
use crate::ui::brand;

pub const SIZE: (f32, f32) = (800.0, 450.0);
/// One seamless loop, in seconds.
pub const LOOP: f64 = 9.4;

const KEY_DOWN: f64 = 0.6;
const SPEECH: f64 = 5.8;
// The key came up just after the last word (and after the partial that arrived at 5.89 s).
const KEY_UP: f64 = KEY_DOWN + SPEECH + 0.12;
const FINAL: f64 = 0.181;
const REWRITE: f64 = 0.118;
const INSERTED: f64 = KEY_UP + FINAL + REWRITE + 0.02;
const DONE_FOR: f64 = 0.9;
const FADE_AT: f64 = LOOP - 0.55;

/// Partials as they arrived (seconds after the key went down).
const PARTIALS: &[(f64, &str)] = &[
    (1.12, "Um."),
    (1.64, "Um, hey Maya."),
    (2.26, "Um, hey Maya, let's put"),
    (2.89, "Um, hey Maya, let's push the launch"),
    (3.48, "Um, hey Maya, let's push the launch to Tuesday."),
    (4.70, "Um, hey Maya, let's push the launch to Tuesday. No way."),
    (5.29, "Um, hey Maya, let's push the launch to Tuesday. No wait."),
    (5.89, "Um, hey Maya, let's push the launch to Tuesday. No wait, Wednesday."),
];
const RESULT: &str = "Hey Maya, let's push the launch to Wednesday. Can you tell the team?";

/// Microphone level every 20 ms (0–255), computed from the take exactly as the app does.
const LEVELS: &[u8] = &[
    186, 195, 198, 193, 193, 188, 184, 177, 181, 180, 178, 164, 141, 102, 44, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    24, 94, 193, 200, 199, 199, 201, 203, 208, 207, 205, 199, 198, 194, 195, 193, 194, 195, 193, 198, 198, 197, 200, 196,
    188, 184, 183, 174, 165, 142, 83, 0, 0, 0, 0, 0, 0, 0, 0, 0, 172, 190, 197, 198, 197, 196, 186, 138,
    90, 86, 119, 117, 0, 0, 85, 119, 195, 199, 198, 192, 174, 172, 170, 144, 52, 76, 182, 197, 194, 193, 191, 195,
    194, 200, 199, 198, 199, 199, 199, 198, 156, 159, 171, 150, 56, 148, 153, 193, 194, 160, 119, 82, 148, 158, 155, 187,
    206, 206, 204, 203, 197, 179, 144, 118, 86, 0, 132, 188, 196, 193, 188, 190, 182, 181, 174, 165, 151, 120, 87, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 171, 203, 206, 200, 200, 199, 199, 198, 196, 187, 184, 191, 196, 198, 196, 193,
    195, 192, 192, 186, 182, 184, 174, 153, 106, 44, 0, 53, 0, 0, 0, 0, 0, 0, 0, 0, 0, 39, 166, 191,
    198, 198, 198, 196, 203, 205, 185, 147, 118, 101, 0, 94, 176, 197, 193, 189, 191, 182, 184, 176, 167, 159, 133, 109,
    46, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 95, 128, 164, 204, 200, 199, 203, 208, 208, 206, 205, 205, 201,
    197, 156, 110, 111, 141, 149, 193, 198, 197, 199, 196, 195, 192, 172, 149, 167, 199, 193, 164, 120, 74, 141, 153, 148,
    178, 203, 201, 200, 199, 198, 199, 196, 194, 193, 192, 201, 203, 199, 185, 131, 67, 0, 0, 0, 0, 0, 0, 0,
    0, 0,
];

pub struct Reel {
    hud: Hud,
    pushed: usize,
    typed: bool,
    text_opacity: f32,
}

fn init() -> Reel {
    let mut hud = Hud::new(Waveform::new(), LiveText::new("0:00"));
    hud.style = Some("Chat message".into());
    Reel { hud, pushed: 0, typed: false, text_opacity: 1.0 }
}

fn noise(i: usize) -> f32 {
    // A quiet room's floor (the take is a clean synthetic recording, silent between phrases).
    let x = (i as u32).wrapping_mul(2_654_435_761).rotate_left(13) % 1000;
    0.18 + x as f32 / 1000.0 * 0.07
}

fn poll(r: &mut Reel, t: f64, tx: &mut Tx) -> bool {
    let t = t % LOOP;
    let since = t - KEY_DOWN;
    let phase = if t < KEY_DOWN {
        Phase::Hidden
    } else if t < KEY_UP {
        Phase::Listening
    } else if t < KEY_UP + FINAL {
        Phase::Working("Zapping…".into())
    } else if t < INSERTED {
        Phase::Working("Polishing…".into())
    } else if t < INSERTED + DONE_FOR {
        Phase::Done("13 words".into())
    } else {
        Phase::Hidden
    };
    if t < KEY_DOWN && r.pushed > 0 {
        r.hud.wave.reset();
        r.pushed = 0;
    }
    if phase == Phase::Listening {
        let want = ((since / 0.02) as usize).min(LEVELS.len());
        while r.pushed < want {
            let l = LEVELS[r.pushed] as f32 / 255.0;
            r.hud.wave.push(l.max(noise(r.pushed)));
            r.pushed += 1;
        }
        r.hud.elapsed.set(format!("0:{:02}", since.max(0.0) as u64));
    }
    let partial = PARTIALS.iter().rev().find(|(at, _)| since >= *at).map(|(_, p)| *p).unwrap_or("");
    let typed = t >= INSERTED;
    let text_opacity = if t >= FADE_AT { 0.0 } else { 1.0 };
    let changed = r.hud.phase != phase || r.hud.partial != partial || r.typed != typed || r.text_opacity != text_opacity;
    r.hud.phase = phase;
    r.hud.partial = partial.to_string();
    r.typed = typed;
    r.text_opacity = text_opacity;
    tx.wake_after(std::time::Duration::from_millis(20));
    changed
}

fn c(hex: &str) -> Color {
    rune::color::hex(hex).unwrap_or(Color::BLACK)
}

const NAME: TextStyle = TextStyle::new(13.0, 700.0);
const MSG: TextStyle = TextStyle::new(14.0, 400.0);
const META: TextStyle = TextStyle::new(11.5, 500.0);
const TITLE: TextStyle = TextStyle::new(14.0, 700.0);

fn message(key: &str, initial: &str, tint: &str, name: &str, time: &str, body: &str) -> El {
    row().key(key).gap(10.0).w_full()
        .child(el().key("avatar").size(32.0, 32.0).radius(9.0).center().fill(c(tint))
            .child(text(initial.to_string()).font(TextStyle::new(14.0, 800.0)).color(Color::WHITE)))
        .child(col().key("lines").gap(2.0).grow(1.0).min_w(0.0)
            .child(row().key("who").gap(8.0).center_y()
                .child(text(name.to_string()).font(NAME).color(c("#1D1A26")))
                .child(text(time.to_string()).font(META).color(c("#8A8496"))))
            .child(text(body.to_string()).font(MSG).color(c("#2B2735"))))
}

fn window(r: &Reel) -> El {
    let caret = el().key("caret").size(2.0, 18.0).radius(1.0).fill(c("#6B4BF5"))
        .looping(rune::LoopSpec::opacity(1.0, 0.0, 0.0, 1.0)).a11y_hidden();
    // Both lines are always there, cross-fading, so the loop's last frame matches its first.
    let shown = if r.typed { r.text_opacity } else { 0.0 };
    let typed = row().key("typed").absolute(14.0, 0.0).h(44.0).center_y().gap(1.0).opacity(shown)
        .child(text(RESULT).key("result").font(MSG).color(c("#1D1A26")))
        .child(caret.clone());
    let placeholder = row().key("empty").absolute(14.0, 0.0).h(44.0).center_y().opacity(1.0 - shown)
        .child(caret)
        .child(text(" Message #launch").key("placeholder").font(MSG).color(c("#A09AAD")));
    col().key("window").w(640.0).h(282.0).radius(14.0).fill(c("#FFFFFF")).clip_rounded(14.0)
        .border(1.0, Color::BLACK.alpha(0.06))
        .shadow(18.0, 48.0, c("#2A1060").alpha(0.35))
        .child(row().key("titlebar").h(42.0).px(16.0).gap(10.0).center_y().w_full().fill(c("#F6F4FA"))
            .child(row().key("dots").gap(6.0).children((0..3).map(|i| el().key(format!("d{i}")).size(10.0, 10.0).radius(5.0).fill(c("#D9D4E3")))))
            .child(text("# launch").key("channel").font(TITLE).color(c("#1D1A26")))
            .child(text("Team chat").key("app").font(META).color(c("#8A8496"))))
        .child(col().key("messages").gap(14.0).padding(18.0).grow(1.0).w_full()
            .child(message("m1", "M", "#FF8A3D", "Maya", "10:41", "Is Tuesday still realistic for the launch?"))
            .child(message("m2", "M", "#FF8A3D", "Maya", "10:42", "QA found two more bugs in the search bar.")))
        .child(el().key("composer-wrap").px(14.0).pb(14.0).w_full()
            .child(el().key("composer").h(44.0).w_full().radius(10.0)
                .border(1.5, c("#B7A6FF"))
                .fill(c("#FFFFFF"))
                .child(placeholder)
                .child(typed)))
}

fn view(r: &Reel, _cx: &mut Cx<Reel>) -> El {
    let visible = r.hud.phase != Phase::Hidden;
    col().key("stage").w_full().h_full().items_center()
        .fill(c("#5B3BE8"))
        .linear_gradient(2.1, [(0.0, c("#5B3BE8")), (0.55, c("#A445D9")), (1.0, c("#FF5C8A"))])
        .child(el().key("top").h(28.0))
        .child(window(r))
        .child(el().key("hud-slot").size(hud::SIZE.0, hud::SIZE.1)
            .opacity(if visible { 1.0 } else { 0.0 })
            .offset(0.0, if visible { 0.0 } else { 10.0 })
            .child(hud::pill(&r.hud)))
}

pub fn run() {
    let spec = AppSpec::<Reel> { fonts: brand::FONTS, families: brand::FAMILIES, poll: Some(poll), ..AppSpec::new("Sayzap demo", SIZE, init, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_is_ordered_and_fits_the_loop() {
        assert!(PARTIALS.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(PARTIALS.last().unwrap().0 < KEY_UP - KEY_DOWN);
        assert!(INSERTED + DONE_FOR < FADE_AT && FADE_AT < LOOP);
        assert_eq!(LEVELS.len(), 290, "20 ms levels for the 5.8 s take");
        assert_eq!(RESULT.split_whitespace().count(), 13);
    }
}
