//! Models: which speech and cleanup models run on this machine, downloads, language, hardware.

use rune::{El, col, el, row, text};
use sayzap_core::models::{self, Kind, ModelSpec};

use super::brand::*;
use crate::state::{Cmd, Ui};

pub const LANGS: &[(&str, &str)] = &[
    ("auto", "Detect automatically"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("sv", "Swedish"),
    ("da", "Danish"),
    ("no", "Norwegian"),
    ("fi", "Finnish"),
    ("cs", "Czech"),
    ("uk", "Ukrainian"),
    ("ru", "Russian"),
    ("tr", "Turkish"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("vi", "Vietnamese"),
    ("id", "Indonesian"),
    ("th", "Thai"),
];

const LANG_LABELS: [&str; 27] = [
    "Detect automatically",
    "English",
    "Spanish",
    "French",
    "German",
    "Italian",
    "Portuguese",
    "Dutch",
    "Polish",
    "Swedish",
    "Danish",
    "Norwegian",
    "Finnish",
    "Czech",
    "Ukrainian",
    "Russian",
    "Turkish",
    "Greek",
    "Hebrew",
    "Arabic",
    "Hindi",
    "Japanese",
    "Korean",
    "Chinese",
    "Vietnamese",
    "Indonesian",
    "Thai",
];

fn model_row(ui: &Ui, p: &Paint, m: &'static ModelSpec) -> El {
    let installed = ui.snap.is_installed(m.id);
    let selected = match m.kind {
        Kind::Stt => ui.settings.stt_model == m.id,
        Kind::Llm => ui.settings.llm_model == m.id,
        Kind::Vad => true,
    };
    let loaded = ui.snap.engine.stt.as_deref() == Some(m.id) || ui.snap.engine.llm.as_deref() == Some(m.id);
    let loading = ui.snap.engine.loading.iter().any(|l| l == m.id);
    let recommended = ui.snap.recommendation.as_ref().is_some_and(|r| r.stt == m.id || r.llm == Some(m.id));
    let download = ui.snap.downloads.get(m.id);
    let id = m.id;
    let kind = m.kind;
    let row_key = format!("model-{id}");
    let memo_ver = (p.dark, p.hair.to_bits(), installed, selected, loaded, loading, recommended, download);
    rune::memo(row_key.clone(), memo_ver, || {
        // Right-hand control stays compact so titles never collide even at 780 px wide.
        let action: El = if let Some(d) = download {
            if d.error.is_some() {
                button(p, "dl-retry", "Retry", false, move |ui: &mut Ui, _| ui.send(Cmd::Download(id.into())))
            } else {
                rune_kit::Button::new("Cancel")
                    .variant(rune_kit::ButtonVariant::Ghost)
                    .on_press(move |ui: &mut Ui| ui.send(Cmd::CancelDownload(id.into())))
                    .build(&p.k)
                    .key("dl-cancel")
            }
        } else if !installed {
            button(p, "download", &format!("Download · {}", mb(m.size)), recommended, move |ui: &mut Ui, _| {
                ui.send(Cmd::Download(id.into()));
                // Only auto-select the newly downloaded model if the current choice isn't installed yet;
                // otherwise keep the user's working model active until they click "Use".
                let should_select = match kind {
                    Kind::Stt => ui.settings.stt_model.is_empty() || !ui.snap.is_installed(&ui.settings.stt_model),
                    Kind::Llm => ui.settings.llm_model.is_empty() || !ui.snap.is_installed(&ui.settings.llm_model),
                    Kind::Vad => false,
                };
                if should_select {
                    ui.change(|s| match kind {
                        Kind::Stt => s.stt_model = id.into(),
                        Kind::Llm => s.llm_model = id.into(),
                        Kind::Vad => {}
                    });
                }
            })
        } else if selected {
            let status_chip = if loaded {
                chip(p, "in-use-chip", "In use", p.mint)
            } else if loading {
                chip(p, "in-use-chip", "Loading…", p.volt)
            } else {
                chip(p, "in-use-chip", "Selected", p.mint)
            };
            row().key("in-use").gap(8.0).center_y()
                .child(status_chip)
                .children((m.kind != Kind::Vad).then(|| {
                    rune_kit::IconButton::new(&I_TRASH)
                        .label(format!("Delete {}", m.name))
                        .on_press(move |ui: &mut Ui| ui.send(Cmd::DeleteModel(id.into())))
                        .build(&p.k)
                        .key("delete")
                }))
        } else {
            row().key("use").gap(8.0).center_y()
                .child(button(p, "use-model", "Use", false, move |ui: &mut Ui, _| {
                    ui.change(|s| match kind {
                        Kind::Stt => s.stt_model = id.into(),
                        Kind::Llm => s.llm_model = id.into(),
                        Kind::Vad => {}
                    })
                }))
                .child(
                    rune_kit::IconButton::new(&I_TRASH)
                        .label(format!("Delete {}", m.name))
                        .on_press(move |ui: &mut Ui| ui.send(Cmd::DeleteModel(id.into())))
                        .build(&p.k)
                        .key("delete"),
                )
        };

        // Full-width download bar or error strip sits cleanly below the model metadata.
        let download_strip: Option<El> = download.map(|d| {
            if let Some(err) = &d.error {
                row().key("dl-error").w_full().gap(8.0).center_y().px(10.0).py(7.0).radius(8.0)
                    .fill(p.tangerine.alpha(if p.dark { 0.14 } else { 0.09 }))
                    .child(el().key("dl-err-dot").size(6.0, 6.0).radius(3.0).fill(p.tangerine).a11y_hidden())
                    .child(text(err.clone()).key("dl-error-text").grow(1.0).shrink().min_w(0.0).wrap().font(SMALL).color(p.tangerine))
            } else {
                let frac = if d.total > 0 { d.done as f32 / d.total as f32 } else { 0.0 };
                col().key("dl-progress").w_full().gap(6.0).pt(4.0)
                    .child(
                        row().key("dl-progress-head").w_full().justify_between().center_y()
                            .child(text(format!("Downloading… {:.0}%", frac * 100.0)).key("dl-pct").font(MONO).color(p.volt))
                            .child(text(format!("{} of {}", mb(d.done), mb(d.total))).key("dl-bytes").font(MONO).color(p.muted())),
                    )
                    .child(bar(p, "dl-bar", frac, p.volt))
            }
        });

        col().key(row_key).w_full().px(14.0).py(12.0).gap(8.0)
            .role("group").label(m.name)
            .child(
                row().key("model-top").w_full().gap(14.0).center_y()
                    .child(
                        col().key("model-text").grow(1.0).shrink().min_w(0.0).gap(5.0)
                            .child(
                                row().key("model-head").w_full().min_w(0.0).gap(8.0).center_y().flex_wrap()
                                    .child(text(m.name).key("model-name").font(H2).color(p.t.text))
                                    .children(recommended.then(|| chip(p, "rec", "Recommended", p.volt)))
                                    .child(text(mb(m.size)).key("model-size").font(MONO).color(p.muted())),
                            )
                            .child(text(m.blurb).key("model-blurb").w_full().wrap().font(SMALL).color(p.muted()))
                            .child(
                                row().key("model-meta").gap(14.0).center_y().flex_wrap()
                                    .child(row().key("speed").gap(6.0).center_y().child(text("Speed").key("speed-l").font(SMALL).color(p.muted())).child(dots(p, "speed-dots", "Speed", m.speed, p.mint)))
                                    .child(row().key("acc").gap(6.0).center_y().child(text("Accuracy").key("acc-l").font(SMALL).color(p.muted())).child(dots(p, "acc-dots", "Accuracy", m.accuracy, p.volt)))
                                    .child(
                                        el().key("model-license-pill").h(18.0).px(6.0).center().radius(5.0).fill(p.surface_inset)
                                            .child(text(m.license).key("model-license").font(MICRO_MONO).color(p.muted())),
                                    ),
                            ),
                    )
                    .child(action),
            )
            .children(download_strip)
    })
}

pub fn view(ui: &Ui, p: &Paint, overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let rec = s.recommendation.as_ref().map(|r| {
        let stt = models::get(r.stt).map(|m| m.name).unwrap_or(r.stt);
        let llm = r.llm.and_then(models::get).map(|m| m.name).unwrap_or("no cleanup model");
        note(p, "rec-note", &format!("Picked for this computer ({}): {stt} + {llm}.", r.reason), p.volt)
    });

    let stt_rows: Vec<El> = models::of_kind(Kind::Stt).map(|m| model_row(ui, p, m)).collect();
    let llm_rows: Vec<El> = models::of_kind(Kind::Llm).map(|m| model_row(ui, p, m)).collect();

    let current_known = LANGS.iter().find(|(c, _)| *c == ui.settings.language).map(|(_, n)| *n);
    let mut lang_builder = rune_kit::Select::new("language", &LANG_LABELS)
        .label("Language")
        .current(current_known)
        .width(210.0)
        .open(ui.popup_is("language"))
        .on_toggle(|ui: &mut Ui| ui.toggle_popup("language"))
        .on_close(|ui: &mut Ui| ui.popup = None)
        .on_choose(|ui: &mut Ui, v: &str, _| {
            let code = LANGS.iter().find(|(_, n)| *n == v).map(|(c, _)| *c).unwrap_or("auto").to_string();
            ui.popup = None;
            ui.change(|s| s.language = code);
        });
    if current_known.is_none() && !ui.settings.language.is_empty() {
        lang_builder = lang_builder.current_label(Some(ui.settings.language.as_str()));
    }
    let lang_select = lang_builder.build(&p.k, overlays);
    let accuracy = rune_kit::SegmentedControl::new(&["Fastest", "Most accurate"], Some(if ui.settings.accuracy == sayzap_proto::Accuracy::Best { 1 } else { 0 }))
        .label("Decoding")
        .on_pick(|ui: &mut Ui, i, _| ui.change(|s| s.accuracy = if i == 1 { sayzap_proto::Accuracy::Best } else { sayzap_proto::Accuracy::Fast }))
        .build(&p.k);
    let speech_settings = section(p, "speech-settings", "Recognition", vec![
        row_item(p, "language-row", "Language", Some("Auto-detect handles 99 languages; picking yours is slightly faster."), lang_select),
        row_item(p, "accuracy-row", "Decoding", Some("Most accurate uses beam search: slightly slower."), accuracy),
        toggle_row(p, "preview-toggle", "Live preview", Some("Show words in the floating bar as you speak."), ui.settings.live_preview, |ui: &mut Ui| ui.change(|s| s.live_preview = !s.live_preview)),
    ]);

    let gpu_text = match (&s.engine.gpu_backend, &s.engine.gpu_name) {
        (Some(b), Some(n)) => format!("{n} · {b}"),
        (Some(b), None) => b.clone(),
        _ if s.engine.ready => "CPU only (no supported GPU found)".into(),
        _ if s.engine.error.is_some() => s.engine.error.clone().unwrap_or_default(),
        _ => "Checking…".into(),
    };
    let machine = s.machine.as_ref().map(|m| format!("{:.0} GB memory · {} CPU threads", m.ram_mb as f64 / 1024.0, m.cpu_threads)).unwrap_or_default();
    let gpu_switch = rune_kit::Switch::new(ui.settings.gpu == sayzap_core::settings::GpuMode::Auto)
        .label("Use the GPU")
        .hide_label()
        .on_toggle(|ui: &mut Ui| ui.change(|s| s.gpu = if s.gpu == sayzap_core::settings::GpuMode::Auto { sayzap_core::settings::GpuMode::Off } else { sayzap_core::settings::GpuMode::Auto }))
        .build(&p.k);
    let bench_busy = s.bench.as_deref() == Some("Running…") || !s.engine.ready;
    let bench_btn = rune_kit::Button::new(if s.bench.as_deref() == Some("Running…") { "Running…" } else { "Run" })
        .variant(rune_kit::ButtonVariant::Neutral)
        .disabled(bench_busy)
        .on_press(|ui: &mut Ui| ui.send(Cmd::Bench))
        .build(&p.k)
        .key("bench");
    let hardware = section(p, "hardware", "Hardware", vec![
        row_item(p, "gpu-row", "Acceleration", Some(&gpu_text), gpu_switch),
        row_item(p, "bench-row", "Speed test", Some(s.bench.as_deref().unwrap_or(&machine)), bench_btn),
    ]);

    let body = col().key("models").w_full().gap(18.0)
        .children(rec)
        .child(section(p, "stt-section", "Speech recognition", stt_rows))
        .child(speech_settings)
        .child(section(p, "llm-section", "Cleanup and rewrites", llm_rows))
        .child(hardware)
        .child(text("Models download once from Hugging Face over HTTPS and are verified against SHA-256 checksums before use. After that, everything runs offline.").key("models-privacy").wrap().font(SMALL).color(p.muted()));
    page(p, "page-models", "Models", "Everything runs on this computer. Bigger models are more accurate; smaller ones are faster.", body)
}
