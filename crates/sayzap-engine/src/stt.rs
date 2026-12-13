//! Speech-to-text worker: owns the whisper model, collects session audio, emits streaming
//! partials while the user talks, and runs the final decode the moment they let go.

use std::borrow::Cow;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use sayzap_proto::{Accuracy, Event, ModelKind, Request};
use sayzap_whisper_sys::{self as whisper, AbortFlag, Context, LoadOptions, Params, RunError, State, Vad};

use crate::{AbortControl, Out, threads};

const SR: usize = whisper::SAMPLE_RATE;
/// First partial once this much audio has arrived.
const FIRST_PARTIAL: usize = SR * 7 / 10;
/// Then one partial per this much new audio.
const PARTIAL_STEP: usize = SR * 45 / 100;
/// Partials look at most this far back (whisper's window is 30 s).
const PARTIAL_WINDOW: usize = SR * 26;
/// Sessions longer than this are cut (10 minutes) so a stuck key can't eat all memory.
const MAX_SESSION: usize = SR * 600;
/// Reusable audio buffer cap kept warm between sessions (~3.8 MB).
const RETAIN_AUDIO_CAP: usize = SR * 60;
/// Internal VAD silence pauses longer than this are compacted down to a brief silence bridge so
/// whisper doesn't waste extra 30 s encoder windows or hallucinate inside long pauses.
const MAX_INTERNAL_SILENCE: usize = SR * 3 / 2;
const SILENCE_BRIDGE: usize = SR * 3 / 10;

pub enum Msg {
    Request(Request),
    Audio { session: u64, samples: Vec<f32> },
    End { id: u64 },
    Cancel { id: u64 },
}

struct Session {
    id: u64,
    samples: Vec<f32>,
    language: Option<String>,
    detected: Option<String>,
    lang_detect_attempts: u8,
    prompt: Option<String>,
    partials: bool,
    accuracy: Accuracy,
    last_partial_at: usize,
    last_partial_text: String,
    has_voiced: bool,
    voiced_checked_to: usize,
}

fn verbose() -> bool {
    static VERBOSE: OnceLock<bool> = OnceLock::new();
    *VERBOSE.get_or_init(|| std::env::var_os("SAYZAP_ENGINE_VERBOSE").is_some())
}

struct Loaded {
    state: State,
    gpu: bool,
    multilingual: bool,
    /// Pre-tokenized prompt cache so whisper.cpp never recompiles its internal regex per decode.
    cached_prompt: Option<(String, Vec<i32>)>,
}

impl Loaded {
    fn prompt_tokens(&mut self, prompt: Option<&str>) -> Option<Vec<i32>> {
        let prompt = prompt.filter(|p| !p.is_empty())?;
        if let Some((cached, toks)) = &self.cached_prompt
            && cached == prompt
        {
            return (!toks.is_empty()).then(|| toks.clone());
        }
        let toks = self.state.tokenize(prompt);
        let ret = (!toks.is_empty()).then(|| toks.clone());
        self.cached_prompt = Some((prompt.to_owned(), toks));
        ret
    }
}

fn recycle_audio_buf(mut buf: Vec<f32>, pool: &mut Vec<f32>) {
    buf.clear();
    if buf.capacity() > RETAIN_AUDIO_CAP {
        buf.shrink_to(RETAIN_AUDIO_CAP);
    }
    if buf.capacity() > pool.capacity() {
        *pool = buf;
    }
}

pub fn worker(rx: Receiver<Msg>, out: Out, abort: AbortControl) {
    let mut model: Option<Loaded> = None;
    let mut vad: Option<Vad> = None;
    let mut session: Option<Session> = None;
    let mut audio_pool: Vec<f32> = Vec::with_capacity(SR * 30);

    let mut pending: std::collections::VecDeque<Msg> = std::collections::VecDeque::new();
    loop {
        // Wait for work; while a session is live, wake regularly to emit partials.
        let msg = if let Some(m) = pending.pop_front() {
            Some(m)
        } else if session.as_ref().is_some_and(|s| s.partials) {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };

        if let Some(msg) = msg {
            match msg {
                Msg::Audio { session: sid, samples } => {
                    if let Some(s) = session.as_mut().filter(|s| s.id == sid)
                        && s.samples.len() < MAX_SESSION
                    {
                        let avail = MAX_SESSION - s.samples.len();
                        let take = samples.len().min(avail);
                        s.samples.extend_from_slice(&samples[..take]);
                    }
                    // Drain any already-queued messages (more audio, or the release) before
                    // deciding on a partial, so a backlog never delays the final decode.
                    while let Ok(next) = rx.try_recv() {
                        match next {
                            Msg::Audio { session: sid2, samples: more } => {
                                if let Some(s) = session.as_mut().filter(|s| s.id == sid2)
                                    && s.samples.len() < MAX_SESSION
                                {
                                    let avail = MAX_SESSION - s.samples.len();
                                    let take = more.len().min(avail);
                                    s.samples.extend_from_slice(&more[..take]);
                                }
                            }
                            other => {
                                pending.push_back(other);
                                break;
                            }
                        }
                    }
                    if !pending.is_empty() {
                        continue;
                    }
                }
                Msg::End { id } => {
                    match session.take() {
                        Some(mut s) if s.id == id => {
                            finish(&out, &mut model, &mut vad, &s, &abort);
                            recycle_audio_buf(std::mem::take(&mut s.samples), &mut audio_pool);
                        }
                        other => {
                            session = other;
                            out.send(&Event::Error { id: Some(id), message: "no such dictation session".into(), fatal: false });
                        }
                    }
                    continue;
                }
                Msg::Cancel { id } => {
                    if session.as_ref().is_some_and(|s| s.id == id)
                        && let Some(s) = session.take()
                    {
                        recycle_audio_buf(s.samples, &mut audio_pool);
                    }
                    continue;
                }
                Msg::Request(req) => match req {
                    Request::LoadStt { path, use_gpu, flash_attn } => {
                        model = None; // free the old one first (VRAM)
                        let t0 = Instant::now();
                        let mut opts = LoadOptions { use_gpu, flash_attn, gpu_device: 0 };
                        let mut loaded = Context::load(Path::new(&path), &opts);
                        if loaded.is_err() && use_gpu {
                            out.log("warn", "GPU load failed; retrying on the CPU");
                            opts.use_gpu = false;
                            opts.flash_attn = false;
                            loaded = Context::load(Path::new(&path), &opts);
                        }
                        match loaded.and_then(|ctx| {
                            let ctx = Arc::new(ctx);
                            let multilingual = ctx.is_multilingual();
                            let info = format!("{} ({})", ctx.model_type(), if multilingual { "multilingual" } else { "English-only" });
                            ctx.new_state().map(|state| (state, info, multilingual))
                        }) {
                            Ok((state, info, multilingual)) => {
                                model = Some(Loaded { state, gpu: opts.use_gpu, multilingual, cached_prompt: None });
                                out.send(&Event::Loaded { model: ModelKind::Stt, ms: t0.elapsed().as_millis() as u64, info, gpu: opts.use_gpu });
                            }
                            Err(e) => out.send(&Event::Error { id: None, message: e, fatal: false }),
                        }
                    }
                    Request::LoadVad { path } => {
                        let t0 = Instant::now();
                        match Vad::load(Path::new(&path), 2) {
                            Ok(v) => {
                                vad = Some(v);
                                out.send(&Event::Loaded { model: ModelKind::Vad, ms: t0.elapsed().as_millis() as u64, info: "silero".into(), gpu: false });
                            }
                            Err(e) => out.send(&Event::Error { id: None, message: e, fatal: false }),
                        }
                    }
                    Request::Unload { model: ModelKind::Stt } => {
                        model = None;
                        out.send(&Event::Unloaded { model: ModelKind::Stt });
                    }
                    Request::Unload { model: ModelKind::Vad } => {
                        vad = None;
                        out.send(&Event::Unloaded { model: ModelKind::Vad });
                    }
                    Request::SessionStart { id, language, prompt, partials, accuracy } => {
                        if let Some(prev) = session.take() {
                            recycle_audio_buf(prev.samples, &mut audio_pool);
                        }
                        let mut samples = std::mem::take(&mut audio_pool);
                        samples.clear();
                        if samples.capacity() < SR * 30 {
                            samples.reserve(SR * 30);
                        }
                        session = Some(Session {
                            id,
                            samples,
                            language: language.filter(|l| !l.is_empty() && l != "auto"),
                            detected: None,
                            lang_detect_attempts: 0,
                            prompt,
                            partials,
                            accuracy,
                            last_partial_at: 0,
                            last_partial_text: String::new(),
                            has_voiced: false,
                            voiced_checked_to: 0,
                        });
                    }
                    Request::TranscribeFile { id, path, language, accuracy } => match crate::wav::read_16k_mono(Path::new(&path)) {
                        Ok(samples) => {
                            let s = Session {
                                id,
                                samples,
                                language: language.filter(|l| !l.is_empty() && l != "auto"),
                                detected: None,
                                lang_detect_attempts: 0,
                                prompt: None,
                                partials: false,
                                accuracy,
                                last_partial_at: 0,
                                last_partial_text: String::new(),
                                has_voiced: false,
                                voiced_checked_to: 0,
                            };
                            finish(&out, &mut model, &mut vad, &s, &abort);
                        }
                        Err(e) => out.send(&Event::Error { id: Some(id), message: e, fatal: false }),
                    },
                    Request::Bench { id, seconds } => match model.as_mut() {
                        Some(m) => {
                            let samples = synthetic_speechlike(seconds.clamp(1.0, 30.0));
                            let params = Params { threads: threads(), language: Some("en".into()), ..Params::default() };
                            let t0 = Instant::now();
                            let r = m.state.full(&params, &samples, &AbortFlag::default());
                            let ms = t0.elapsed().as_millis() as u64;
                            match r {
                                Ok(()) => {
                                    let audio_ms = (samples.len() * 1000 / SR) as u64;
                                    out.send(&Event::BenchDone { id, audio_ms, decode_ms: ms, realtime_factor: ms as f32 / audio_ms.max(1) as f32 });
                                }
                                Err(e) => out.send(&Event::Error { id: Some(id), message: format!("benchmark failed: {e:?}"), fatal: false }),
                            }
                        }
                        None => out.send(&Event::Error { id: Some(id), message: "no speech model loaded".into(), fatal: false }),
                    },
                    other => out.log("warn", format!("stt worker ignored {other:?}")),
                },
            }
        }

        // Partial decode, if due.
        if let (Some(s), Some(m)) = (session.as_mut(), model.as_mut())
            && s.partials
            && s.samples.len() >= FIRST_PARTIAL
            && s.samples.len() - s.last_partial_at >= if s.last_partial_at == 0 { 0 } else { PARTIAL_STEP }
        {
            s.last_partial_at = s.samples.len();
            if !s.has_voiced {
                let start = s.voiced_checked_to.saturating_sub(SR * 3 / 100);
                s.has_voiced = has_voice(&s.samples[start..]);
                s.voiced_checked_to = s.samples.len();
                if !s.has_voiced {
                    continue;
                }
            }
            let window = &s.samples[s.samples.len().saturating_sub(PARTIAL_WINDOW)..];
            // Let whisper auto-detect language inside the single abortable `full()` pass on the
            // first partial (and at most one re-check once 3 s of speech has arrived) instead of
            // running a separate unabortable double-encoder `detect_language()` pass.
            let run_detect = s.language.is_none()
                && m.multilingual
                && (s.lang_detect_attempts == 0 || (s.lang_detect_attempts == 1 && s.samples.len() >= SR * 3));
            let lang = if !m.multilingual {
                Some("en".into())
            } else if run_detect {
                None
            } else {
                s.language.clone().or_else(|| s.detected.clone())
            };
            let prompt_tokens = m.prompt_tokens(s.prompt.as_deref());
            let params = Params {
                language: lang,
                threads: threads(),
                prompt_tokens,
                single_segment: true,
                temperature_fallback: false,
                audio_ctx: partial_audio_ctx(window.len(), m.gpu),
                max_tokens: 160,
                ..Params::default()
            };
            if !abort.begin_partial(s.id) {
                return;
            }
            let t0 = Instant::now();
            let res = m.state.full(&params, window, abort.flag());
            abort.end_decode();
            match res {
                Ok(()) => {
                    if run_detect {
                        s.lang_detect_attempts = s.lang_detect_attempts.saturating_add(1);
                        if let Some(found) = m.state.language() {
                            s.detected = Some(found);
                        }
                    }
                    let text = join_segments(&m.state.segments());
                    let text = filter_hallucination(&text, window);
                    if !text.is_empty() && text != s.last_partial_text {
                        s.last_partial_text = text.clone();
                        out.send(&Event::Partial { id: s.id, text, audio_ms: (s.samples.len() * 1000 / SR) as u64 });
                    }
                    if verbose() {
                        eprintln!("[engine] partial {:.1}s audio in {} ms", window.len() as f32 / SR as f32, t0.elapsed().as_millis());
                    }
                }
                Err(RunError::Aborted) => {} // the user released; End is queued
                Err(RunError::Failed(rc)) => out.log("warn", format!("partial decode failed ({rc})")),
            }
        }
    }
}

/// The encoder only needs enough context for the audio it has (plus margin); on the CPU this
/// is the biggest speed-up for partials. The final decode always uses the full window.
fn partial_audio_ctx(samples: usize, gpu: bool) -> i32 {
    if gpu {
        return 0;
    }
    let secs = samples as f32 / SR as f32;
    let ctx = ((secs + 2.0) * 50.0).ceil() as i32;
    (((ctx + 63) / 64) * 64).clamp(256, 1500)
}

/// Converts VAD `(start_ms, end_ms)` segments into padded speech spans and compacts long internal
/// silences (`> 1.5 s`) down to a short 300 ms silence bridge. Returns a zero-copy borrow whenever
/// no internal compaction is needed.
fn compact_vad_segments<'a>(samples: &'a [f32], segs: &[(i64, i64)]) -> Option<Cow<'a, [f32]>> {
    if segs.is_empty() || samples.is_empty() {
        return None;
    }
    let pad = SR / 4;
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(segs.len());
    for &(t0, t1) in segs {
        let start = (t0.max(0) as usize * SR / 1000).saturating_sub(pad).min(samples.len());
        let end = ((t1.max(0) as usize * SR / 1000) + pad).min(samples.len());
        if end <= start {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && start <= last.1 + MAX_INTERNAL_SILENCE
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }
    if merged.is_empty() {
        return None;
    }
    if merged.len() == 1 {
        let (start, end) = merged[0];
        return Some(Cow::Borrowed(&samples[start..end]));
    }
    let total: usize = merged.iter().map(|(a, b)| b - a).sum::<usize>() + SILENCE_BRIDGE * (merged.len() - 1);
    let mut out = Vec::with_capacity(total);
    for (i, (start, end)) in merged.into_iter().enumerate() {
        if i > 0 {
            out.resize(out.len() + SILENCE_BRIDGE, 0.0);
        }
        out.extend_from_slice(&samples[start..end]);
    }
    Some(Cow::Owned(out))
}

fn finish(out: &Out, model: &mut Option<Loaded>, vad: &mut Option<Vad>, s: &Session, abort: &AbortControl) {
    let audio_ms = (s.samples.len() * 1000 / SR) as u64;
    let Some(m) = model.as_mut() else {
        out.send(&Event::Error { id: Some(s.id), message: "the speech model isn't loaded yet".into(), fatal: false });
        return;
    };
    let t0 = Instant::now();
    // Trim leading/trailing silence and compact long internal pauses so silence can't waste
    // extra 30 s encoder windows or turn into hallucinated text.
    let clip: Cow<'_, [f32]> = match vad.as_mut() {
        Some(v) => {
            let segs = v.speech_segments(&s.samples);
            match compact_vad_segments(&s.samples, &segs) {
                Some(c) => c,
                None => {
                    out.send(&Event::Final { id: s.id, text: String::new(), language: s.language.clone(), audio_ms, decode_ms: t0.elapsed().as_millis() as u64, speech: false });
                    return;
                }
            }
        }
        None => {
            if !has_voice(&s.samples) {
                out.send(&Event::Final { id: s.id, text: String::new(), language: s.language.clone(), audio_ms, decode_ms: 0, speech: false });
                return;
            }
            Cow::Borrowed(&s.samples[..])
        }
    };
    // Whisper needs a little over a second to settle; pad very short clips with silence.
    let mut padded;
    let clip: &[f32] = if clip.len() < SR + SR / 4 {
        padded = clip.into_owned();
        padded.resize(SR + SR / 4, 0.0);
        &padded[..]
    } else {
        &clip[..]
    };
    let language = if !m.multilingual {
        Some("en".into())
    } else {
        s.language.clone().or_else(|| s.detected.clone())
    };
    let prompt_tokens = m.prompt_tokens(s.prompt.as_deref());
    let params = Params {
        language: language.clone(),
        threads: threads(),
        beam_size: if s.accuracy == Accuracy::Best { 5 } else { 0 },
        prompt_tokens,
        single_segment: clip.len() <= SR * 28,
        vad_model: None,
        ..Params::default()
    };
    if !abort.begin_final(s.id) {
        return;
    }
    let res = m.state.full(&params, clip, abort.flag());
    abort.end_decode();
    match res {
        Ok(()) => {
            let segments = m.state.segments();
            let text = filter_hallucination(&join_segments(&segments), clip);
            let detected = m.state.language().or(language);
            out.send(&Event::Final {
                id: s.id,
                speech: !text.is_empty(),
                text,
                language: detected,
                audio_ms,
                decode_ms: t0.elapsed().as_millis() as u64,
            });
        }
        Err(RunError::Aborted) => {}
        Err(e) => out.send(&Event::Error { id: Some(s.id), message: format!("transcription failed: {e:?}"), fatal: false }),
    }
}

fn join_segments(segments: &[whisper::Segment]) -> String {
    let mut text = String::new();
    for seg in segments {
        if seg.no_speech_prob > 0.85 && seg.text.trim().len() < 24 {
            continue;
        }
        let t = seg.text.trim();
        if t.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(t);
    }
    strip_annotations(&text)
}

/// Removes non-speech annotations whisper sometimes emits: "[BLANK_AUDIO]", "(music)", "♪".
fn strip_annotations(text: &str) -> String {
    const SOUNDS: &[&str] = &["music", "laughs", "laughing", "applause", "silence", "inaudible", "coughs", "sighs", "background noise", "noise", "upbeat music", "blank_audio"];
    let mut out = String::with_capacity(text.len());
    let mut depth_sq = 0usize;
    let mut prev_space = true;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let ch = text[i..].chars().next().unwrap();
        let next_i = i + ch.len_utf8();
        match ch {
            '[' => depth_sq += 1,
            ']' if depth_sq > 0 => depth_sq -= 1,
            '♪' | '♫' => {}
            _ if depth_sq > 0 => {}
            '(' => {
                // Drop parenthesised sound descriptions like "(laughs)" / "(music)" case-insensitively
                // in a single pass with zero format allocations, while keeping normal parentheticals.
                if let Some(rel_close) = bytes[next_i..].iter().position(|&b| b == b')') {
                    let inner = &text[next_i..next_i + rel_close];
                    if SOUNDS.iter().any(|s| inner.eq_ignore_ascii_case(s)) {
                        i = next_i + rel_close + 1;
                        continue;
                    }
                }
                out.push('(');
                prev_space = false;
            }
            c if c.is_whitespace() => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c => {
                out.push(c);
                prev_space = false;
            }
        }
        i = next_i;
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Whisper's well-known phantom phrases on near-silence or noise.
pub fn filter_hallucination(text: &str, samples: &[f32]) -> String {
    let t = text.trim();
    if t.is_empty() {
        return String::new();
    }
    // Longest phantom is < 64 bytes; skip normalization and audio scanning for longer transcripts.
    if t.len() > 80 {
        return t.to_string();
    }
    // Unmistakable YouTube / subtitle-corpus hallucinations: suppress on either very short clips
    // or quiet clips.
    const SUBTITLE_PHANTOMS: &[&str] = &[
        "thanks for watching",
        "thank you for watching",
        "thank you so much for watching",
        "please subscribe",
        "subscribe to my channel",
        "like and subscribe",
        "subtitles by the amaraorg community",
        "subtitles by",
        "transcription by castingwords",
        "untertitel im auftrag des zdf",
        "soustitres réalisés par la communauté damaraorg",
        "ご視聴ありがとうございました",
    ];
    // Common short real-world utterances that Whisper also emits on near-silence: only drop when
    // the audio itself is near-silent (never drop loud short dictations like "Thank you." or "Okay.").
    const SHORT_WORD_PHANTOMS: &[&str] = &["thank you", "you", "bye", "so", "okay", "oh", "hmm"];
    let mut norm = String::with_capacity(t.len());
    let mut prev_space = true;
    for c in t.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                norm.push(lc);
            }
            prev_space = false;
        } else if c.is_whitespace() && !prev_space {
            norm.push(' ');
            prev_space = true;
        }
    }
    if norm.ends_with(' ') {
        norm.pop();
    }
    if SUBTITLE_PHANTOMS.contains(&norm.as_str()) && (samples.len() < SR * 2 || peak_rms_db(samples) < -38.0) {
        return String::new();
    }
    if SHORT_WORD_PHANTOMS.contains(&norm.as_str()) && peak_rms_db(samples) < -38.0 {
        return String::new();
    }
    t.to_string()
}

/// True when any 30 ms window rises above a speech-ish level (-45 dBFS).
pub fn has_voice(samples: &[f32]) -> bool {
    // 10^(-45 / 10) = 3.1622777e-5 (comparing mean-square directly avoids sqrt + log10 per chunk).
    const THRESHOLD_MEAN_SQ: f32 = 3.162_277_7e-5;
    let win = SR * 3 / 100;
    for chunk in samples.chunks(win) {
        if chunk.is_empty() {
            continue;
        }
        let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
        if mean_sq > THRESHOLD_MEAN_SQ {
            return true;
        }
    }
    false
}

fn peak_rms_db(samples: &[f32]) -> f32 {
    let win = SR * 3 / 100;
    let mut peak_sq = 0f32;
    for chunk in samples.chunks(win) {
        if chunk.is_empty() {
            continue;
        }
        let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
        peak_sq = peak_sq.max(mean_sq);
    }
    10.0 * peak_sq.max(1e-18).log10()
}

/// Deterministic speech-band noise for timing runs (content doesn't matter for speed).
fn synthetic_speechlike(seconds: f32) -> Vec<f32> {
    let n = (seconds * SR as f32) as usize;
    let mut x: u32 = 0x1234_5678;
    (0..n)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let noise = (x as f32 / u32::MAX as f32) * 2.0 - 1.0;
            let t = i as f32 / SR as f32;
            let env = 0.5 + 0.5 * (t * 3.1).sin();
            0.08 * env * (noise * 0.5 + (t * 2.0 * std::f32::consts::PI * 180.0).sin() * 0.5)
        })
        .collect()
}

// ---------------------------------------------------------------- developer CLI

pub fn cli_transcribe(args: &[String], wav: &str) -> i32 {
    let Some(model_path) = crate::flag(args, "--model") else {
        eprintln!("--model <ggml.bin> required");
        return 2;
    };
    let samples = match crate::wav::read_16k_mono(Path::new(wav)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let use_gpu = !args.iter().any(|a| a == "--cpu");
    let t0 = Instant::now();
    let ctx = match Context::load(Path::new(&model_path), &LoadOptions { use_gpu, flash_attn: use_gpu, gpu_device: 0 }) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let mut state = ctx.new_state().expect("state");
    let load_ms = t0.elapsed().as_millis();
    if let Some(vad_path) = crate::flag(args, "--vad") {
        let mut vad = Vad::load(Path::new(&vad_path), 2).expect("vad");
        let segs = vad.speech_segments(&samples);
        println!("vad segments (ms): {segs:?}");
    }
    let prompt_tokens = crate::flag(args, "--prompt").map(|p| state.tokenize(&p)).filter(|t| !t.is_empty());
    let params = Params {
        language: crate::flag(args, "--lang"),
        threads: threads(),
        beam_size: if args.iter().any(|a| a == "--best") { 5 } else { 0 },
        prompt_tokens,
        single_segment: samples.len() <= SR * 28,
        audio_ctx: crate::flag(args, "--audio-ctx").and_then(|v| v.parse().ok()).unwrap_or(0),
        ..Params::default()
    };
    // Warm-up run (first GPU use compiles pipelines), then the timed run.
    let _ = state.full(&params, &samples[..samples.len().min(SR * 2)], &AbortFlag::default());
    let t1 = Instant::now();
    if let Err(e) = state.full(&params, &samples, &AbortFlag::default()) {
        eprintln!("failed: {e:?}");
        return 1;
    }
    let ms = t1.elapsed().as_millis();
    let text = join_segments(&state.segments());
    println!("model load {load_ms} ms | {:.2} s audio decoded in {ms} ms | language {:?} | gpu {use_gpu}", samples.len() as f32 / SR as f32, state.language());
    println!("{text}");
    0
}

pub fn cli_bench(args: &[String]) -> i32 {
    let Some(model_path) = crate::flag(args, "--model") else {
        eprintln!("--model <ggml.bin> required");
        return 2;
    };
    let seconds: f32 = crate::flag(args, "--seconds").and_then(|v| v.parse().ok()).unwrap_or(8.0);
    let use_gpu = !args.iter().any(|a| a == "--cpu");
    let ctx = Arc::new(Context::load(Path::new(&model_path), &LoadOptions { use_gpu, flash_attn: use_gpu, gpu_device: 0 }).expect("load"));
    let mut state = ctx.new_state().expect("state");
    let samples = synthetic_speechlike(seconds);
    let params = Params { language: Some("en".into()), threads: threads(), ..Params::default() };
    let _ = state.full(&params, &samples[..SR * 2], &AbortFlag::default());
    let t0 = Instant::now();
    state.full(&params, &samples, &AbortFlag::default()).expect("run");
    let ms = t0.elapsed().as_millis();
    println!("{seconds:.1} s synthetic audio in {ms} ms (RTF {:.3}), gpu {use_gpu}", ms as f32 / (seconds * 1000.0));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_annotations_and_phantoms() {
        assert_eq!(strip_annotations("[BLANK_AUDIO] Hello there. (music)"), "Hello there.");
        assert_eq!(strip_annotations("Call me (maybe) later ♪"), "Call me (maybe) later");
        let silence = vec![0.0f32; SR * 3];
        assert_eq!(filter_hallucination("Thank you.", &silence), "");
        assert_eq!(filter_hallucination("Thanks for watching!", &silence), "");
        assert_eq!(filter_hallucination("Sous-titres réalisés par la communauté d'Amara.org", &silence), "");
        // Loud short clips (< 2 s, e.g. after VAD trimming) must never drop valid short phrases.
        let loud_short: Vec<f32> = (0..(SR * 11 / 10)).map(|i| ((i as f32) * 0.05).sin() * 0.3).collect();
        assert_eq!(filter_hallucination("Thank you.", &loud_short), "Thank you.");
        assert_eq!(filter_hallucination("Okay.", &loud_short), "Okay.");
        assert_eq!(filter_hallucination("Bye.", &loud_short), "Bye.");
        // Unmistakable YouTube subtitle phantoms are still dropped on short clips.
        assert_eq!(filter_hallucination("Thanks for watching!", &loud_short), "");
        assert_eq!(filter_hallucination("Ship it on Thursday.", &silence), "Ship it on Thursday.");
    }

    #[test]
    fn voice_detection_threshold() {
        assert!(!has_voice(&vec![0.0005f32; SR]));
        let tone: Vec<f32> = (0..SR).map(|i| ((i as f32) * 0.07).sin() * 0.1).collect();
        assert!(has_voice(&tone));
    }

    #[test]
    fn audio_ctx_for_partials() {
        assert_eq!(partial_audio_ctx(SR * 2, true), 0);
        assert_eq!(partial_audio_ctx(SR * 2, false), 256);
        assert_eq!(partial_audio_ctx(SR * 10, false), 640);
        assert_eq!(partial_audio_ctx(SR * 40, false), 1500);
    }

    #[test]
    fn compacts_long_internal_vad_silences() {
        // 10 seconds of audio: speech at 0.5-1.5 s and 6.0-7.0 s (4.5 s silence gap).
        let samples = vec![0.25f32; SR * 10];
        let single = compact_vad_segments(&samples, &[(500, 1500)]).unwrap();
        assert!(matches!(single, Cow::Borrowed(_)));
        assert_eq!(single.len(), SR * 3 / 2); // 1.0 s + 0.25 s pad on each side

        let compacted = compact_vad_segments(&samples, &[(500, 1500), (6000, 7000)]).unwrap();
        assert!(matches!(compacted, Cow::Owned(_)));
        // Two 1.5 s padded speech segments + 0.3 s silence bridge = 3.3 s (down from 7.0 s).
        assert_eq!(compacted.len(), SR * 3 + SILENCE_BRIDGE);
    }

    #[test]
    fn scoped_abort_does_not_abort_final_on_session_end() {
        let abort = AbortControl::new();
        assert!(abort.begin_final(1));
        abort.abort_partial(1);
        assert!(!abort.flag().is_set());
        abort.abort_partial(2);
        assert!(!abort.flag().is_set());
        abort.abort_session(2);
        assert!(!abort.flag().is_set());
        abort.abort_session(1);
        assert!(abort.flag().is_set());
        abort.end_decode();
        assert!(!abort.flag().is_set());
    }
}
