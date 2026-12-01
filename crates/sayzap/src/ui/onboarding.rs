//! The first-run guide: permissions, keys, models, a practice dictation.

use rune::{Color, El, TextStyle, col, el, icon, row, text};
use sayzap_core::models;

use super::brand::*;
use crate::state::{Cmd, MicState, OnboardingStep, Ui};

fn step_index(step: OnboardingStep) -> (usize, usize) {
    let steps = OnboardingStep::steps();
    (steps.iter().position(|s| *s == step).unwrap_or(0), steps.len())
}

pub fn next(ui: &mut Ui) {
    let steps = OnboardingStep::steps();
    if let Some(cur) = ui.onboarding {
        let i = steps.iter().position(|s| *s == cur).unwrap_or(0);
        match steps.get(i + 1) {
            Some(n) => ui.onboarding = Some(*n),
            None => finish(ui),
        }
    }
}

pub fn back(ui: &mut Ui) {
    let steps = OnboardingStep::steps();
    if let Some(cur) = ui.onboarding {
        let i = steps.iter().position(|s| *s == cur).unwrap_or(0);
        if i > 0 {
            ui.onboarding = Some(steps[i - 1]);
        }
    }
}

pub fn finish(ui: &mut Ui) {
    ui.onboarding = None;
    ui.change(|s| s.onboarding_done = true);
}

fn progress(p: &Paint, step: OnboardingStep) -> El {
    let (i, n) = step_index(step);
    let mut r = row().key("progress").gap(6.0).role("progressbar").label(format!("Step {} of {n}", i + 1)).range_value((i + 1) as f64, 1.0, n as f64);
    for k in 0..n {
        r = r.child(el().key(format!("pip{k}")).h(6.0).w(if k == i { 26.0 } else { 6.0 }).radius(3.0)
            .fill(if k <= i { p.volt } else { p.t.control_track }).motion(rune::tok::motion::SNAPPY).a11y_hidden());
    }
    r
}

fn frame(p: &Paint, step: OnboardingStep, art: El, title: &str, body: &str, content: Option<El>, primary: (&str, fn(&mut Ui, &mut rune::Tx)), secondary: Option<(&str, fn(&mut Ui, &mut rune::Tx))>) -> El {
    let (i, _) = step_index(step);
    col()
        .key("onboarding")
        .role("dialog")
        .label(title.to_string())
        .w_full()
        .h_full()
        .center()
        .fill(p.bg)
        .child(
            col().key(format!("step-{i}"))
                .w(520.0)
                .gap(18.0)
                .center_x_items()
                .child(progress(p, step))
                .child(art)
                .child(text(title.to_string()).key("ob-title").role("heading").level(1).font(DISPLAY).color(p.t.text).align(rune::Align::Center))
                .child(text(body.to_string()).key("ob-body").w_full().wrap().font(TextStyle::new(14.0, 400.0)).color(p.muted()).align(rune::Align::Center))
                .children(content)
                .child(
                    row().key("ob-actions").gap(10.0).pt(6.0).center_y()
                        .children(secondary.map(|(label, f)| button(p, "ob-secondary", label, false, f)))
                        .child(cta(p, "ob-next", primary.0, primary.1)),
                )
                .children((i > 0 && step != OnboardingStep::Done).then(|| link(p, "ob-back", "Back", |ui: &mut Ui, _| back(ui)))),
        )
}

fn art_icon(p: &Paint, ico: &'static rune::Icon, tint: Color) -> El {
    el().key("ob-art").size(84.0, 84.0).radius(26.0).center()
        .fill(tint.alpha(if p.dark { 0.18 } else { 0.12 }))
        .border(1.0, tint.alpha(0.4))
        .child(icon(ico, 40.0).color(tint))
        .a11y_hidden()
}

pub fn view(ui: &Ui, p: &Paint, overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let ptt = super::home::hotkey_label(&ui.settings.ptt_hotkey);
    match ui.onboarding.unwrap_or(OnboardingStep::Welcome) {
        OnboardingStep::Welcome => frame(
            p,
            OnboardingStep::Welcome,
            logo(p, 96.0),
            "Say it. Zap. It's typed.",
            "Sayzap turns your voice into clean, punctuated text in any app — on this computer, with nothing sent anywhere. Let's get you set up; it takes about a minute.",
            Some(row().key("ob-points").gap(8.0).flex_wrap().justify_center()
                .child(chip(p, "pt-private", "100% on-device", p.mint))
                .child(chip(p, "pt-langs", "99 languages", p.volt))
                .child(chip(p, "pt-once", "Pay once", p.pop))),
            ("Get started", |ui, _| next(ui)),
            None,
        ),
        OnboardingStep::Microphone => {
            let (title, body, granted) = match s.mic {
                MicState::Granted => ("Microphone: all set", "Sayzap only listens while you hold the key — and the audio never leaves this computer.", true),
                MicState::Denied => ("Microphone access is off", "Turn on Sayzap in your system's microphone privacy settings, then come back.", false),
                MicState::Unknown => ("Let Sayzap hear you", "Sayzap only listens while you hold the key. The audio is turned into text right here and then thrown away.", false),
            };
            frame(
                p,
                OnboardingStep::Microphone,
                art_icon(p, &I_MIC, if granted { p.mint } else { p.pop }),
                title,
                body,
                None,
                if granted { ("Continue", |ui, _| next(ui)) } else { ("Allow microphone", |ui, _| ui.send(Cmd::RequestMicrophone)) },
                Some(if s.mic == MicState::Denied { ("Open settings", |ui, _| ui.send(Cmd::OpenPrivacy("microphone"))) } else { ("Skip", |ui, _| next(ui)) }),
            )
        }
        OnboardingStep::Accessibility => {
            let ok = s.accessibility;
            frame(
                p,
                OnboardingStep::Accessibility,
                art_icon(p, &I_LOCK, if ok { p.mint } else { p.volt }),
                if ok { "Accessibility: all set" } else { "Let Sayzap type for you" },
                if ok {
                    "Sayzap can now notice the hold-to-talk key and type into the app you're using."
                } else {
                    "macOS asks you to approve apps that type into other apps. Click below, then switch on Sayzap under Privacy & Security › Accessibility. Sayzap never reads what's on your screen."
                },
                None,
                if ok { ("Continue", |ui, _| next(ui)) } else { ("Open Accessibility settings", |ui, _| ui.send(Cmd::RequestAccessibility)) },
                Some(if ok { ("Back", |ui, _| back(ui)) } else { ("I'll do it later", |ui, _| next(ui)) }),
            )
        }
        OnboardingStep::Hotkey => {
            let options = super::settings::ptt_options();
            let labels: Vec<String> = options.iter().map(|(_, l)| l.clone()).collect();
            let current = super::home::hotkey_label(&ui.settings.ptt_hotkey);
            let select = rune_kit::Select::new("ob-ptt", &labels)
                .label("Hold-to-talk key")
                .current(Some(&current))
                .width(240.0)
                .open(ui.popup_is("ob-ptt"))
                .on_toggle(|ui: &mut Ui| ui.toggle_popup("ob-ptt"))
                .on_close(|ui: &mut Ui| ui.popup = None)
                .on_choose(move |ui: &mut Ui, v: &str, _| {
                    ui.popup = None;
                    if let Some((value, _)) = options.iter().find(|(_, l)| l == v) {
                        let value = value.to_string();
                        ui.change(|s| s.ptt_hotkey = value);
                    }
                })
                .build(&p.k, overlays);
            frame(
                p,
                OnboardingStep::Hotkey,
                row().key("ob-keys").gap(10.0).center_y().child(keycap(p, "ob-cap", &ptt, true)).a11y_hidden(),
                "Hold a key, talk, let go",
                &format!("Hold {ptt} while you speak; the words land when you let go. Double-tap it to keep listening hands-free. Pick another key if you use this one for something else."),
                Some(col().key("ob-hotkey").gap(8.0).center_x_items().child(select)
                    .children(s.hotkey_error.as_ref().map(|e| text(e.clone()).key("ob-hotkey-error").wrap().font(SMALL).color(p.tangerine)))),
                ("Continue", |ui, _| next(ui)),
                Some(("Back", |ui, _| back(ui))),
            )
        }
        OnboardingStep::Models => {
            let rec = s.recommendation.clone();
            let stt = models::get(&ui.settings.stt_model).or_else(|| rec.as_ref().and_then(|r| models::get(r.stt)));
            let llm = models::get(&ui.settings.llm_model).or_else(|| rec.as_ref().and_then(|r| r.llm.and_then(models::get)));
            let mut list = col().key("ob-models").w_full().gap(10.0);
            for m in [stt, llm].into_iter().flatten() {
                let installed = s.is_installed(m.id);
                let d = s.downloads.get(m.id);
                let frac = d.map(|d| if d.total > 0 { d.done as f32 / d.total as f32 } else { 0.0 }).unwrap_or(if installed { 1.0 } else { 0.0 });
                list = list.child(col().key(format!("ob-model-{}", m.id)).w_full().gap(6.0).padding(14.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
                    .child(row().key("ob-model-head").justify_between().center_y()
                        .child(text(m.name).key("ob-model-name").font(H2).color(p.t.text))
                        .child(text(if installed { "Ready".to_string() } else if let Some(d) = d.filter(|d| d.error.is_some()) { d.error.clone().unwrap_or_default() } else { format!("{} of {}", mb(d.map(|d| d.done).unwrap_or(0)), mb(m.size)) }).key("ob-model-state").font(MONO).color(if installed { p.mint } else { p.muted() })))
                    .child(bar(p, "ob-model-bar", frac, if installed { p.mint } else { p.volt })));
            }
            let reason = rec.as_ref().map(|r| r.reason.clone()).unwrap_or_else(|| "Checking this computer…".into());
            let all_ready = [stt, llm].into_iter().flatten().all(|m| s.is_installed(m.id));
            let downloading = !s.downloads.is_empty() && s.downloads.values().all(|d| d.error.is_none());
            frame(
                p,
                OnboardingStep::Models,
                art_icon(p, &I_CHIP, p.volt),
                "Download your models",
                &format!("Picked for this computer: {reason}. They download once, are checked against their published checksums, then work offline forever."),
                Some(list),
                if all_ready {
                    ("Continue", |ui, _| next(ui))
                } else if downloading {
                    ("Continue while it downloads", |ui, _| next(ui))
                } else {
                    ("Download", |ui, _| {
                        let ids: Vec<String> = [ui.settings.stt_model.clone(), ui.settings.llm_model.clone()].into_iter().filter(|i| !i.is_empty() && !ui.snap.is_installed(i)).collect();
                        for id in ids {
                            ui.send(Cmd::Download(id));
                        }
                    })
                },
                Some(("Back", |ui, _| back(ui))),
            )
        }
        OnboardingStep::Try => frame(
            p,
            OnboardingStep::Try,
            row().key("ob-try-art").gap(10.0).center_y().child(keycap(p, "ob-try-cap", &ptt, true)).a11y_hidden(),
            "Try it",
            &format!("Click the box, hold {ptt}, and say: “Um, let's meet on Tuesday — no wait, Wednesday.”"),
            Some(rune_kit::TextArea::new(&ui.try_edit).label("Practice area").placeholder("Your words appear here…").on_edit(|ui: &mut Ui| &mut ui.try_edit).build(&p.k).key("ob-try-area").w_full().min_h(90.0)),
            ("Looks good", |ui, _| next(ui)),
            Some(("Back", |ui, _| back(ui))),
        ),
        OnboardingStep::Done => frame(
            p,
            OnboardingStep::Done,
            art_icon(p, &I_BOLT, p.zap),
            "You're all set",
            &format!("Sayzap lives in your {} — hold {ptt} anywhere to dictate. Your 14-day trial includes everything.", if cfg!(target_os = "macos") { "menu bar" } else { "system tray" }),
            None,
            ("Start dictating", |ui, tx| {
                finish(ui);
                tx.close_window();
            }),
            Some(("Open Sayzap", |ui, _| finish(ui))),
        ),
    }
}

trait CenterItems {
    fn center_x_items(self) -> Self;
}

impl CenterItems for El {
    /// Centres children across a column.
    fn center_x_items(self) -> Self {
        self.items_center()
    }
}
