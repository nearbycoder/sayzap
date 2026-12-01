//! `sayzap-eval`: end-to-end check of the engine over the real protocol.
//!
//! ```text
//! SAYZAP_ENGINE=target/release/sayzap-engine cargo run -p sayzap-eval --release -- \
//!     --models <dir with ggml/gguf files> --stt ggml-large-v3-turbo-q5_0.bin --llm Qwen3.5-2B-Q4_K_M.gguf \
//!     clip1.wav clip2.wav …
//! ```
//!
//! For each clip: streams it in real time (20 ms chunks) as a live dictation, reports partial
//! latency and the time from "key released" to final text, then runs every rewrite style through
//! the real prompts and acceptance checks.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sayzap_core::{cleanup, engine::EngineClient, prompts, styles::Style};
use sayzap_proto::{Accuracy, ChatFormat, Event, Request};

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn read_wav(path: &Path) -> Vec<f32> {
    let mut r = hound::WavReader::open(path).expect("wav");
    let spec = r.spec();
    assert_eq!(spec.sample_rate, 16_000, "{}: convert to 16 kHz first", path.display());
    let scale = (1u64 << (spec.bits_per_sample - 1)) as f32;
    let ch = spec.channels as usize;
    let raw: Vec<f32> = r.samples::<i32>().map(|s| s.unwrap() as f32 / scale).collect();
    raw.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let models = PathBuf::from(flag(&args, "--models").expect("--models <dir>"));
    let stt = flag(&args, "--stt").unwrap_or_else(|| "ggml-large-v3-turbo-q5_0.bin".into());
    let llm = flag(&args, "--llm");
    let realtime = !args.iter().any(|a| a == "--fast");
    let clips: Vec<PathBuf> = args.iter().filter(|a| a.ends_with(".wav")).map(PathBuf::from).collect();
    let exe = sayzap_core::engine::locate().expect("set SAYZAP_ENGINE to the engine binary");

    let t0 = Instant::now();
    let engine = EngineClient::spawn(&exe, None, || {}).expect("spawn engine");
    let ready = engine.wait_for(Duration::from_secs(30), |e| matches!(e, Event::Ready { .. })).expect("engine ready");
    if let Event::Ready { gpu_backend, devices, .. } = &ready {
        println!("engine ready in {} ms; gpu {:?}; {} device(s)", t0.elapsed().as_millis(), gpu_backend, devices.len());
    }
    engine.send(&Request::LoadStt { path: models.join(&stt).display().to_string(), use_gpu: true, flash_attn: true }).unwrap();
    let loaded = engine.wait_for(Duration::from_secs(120), |e| matches!(e, Event::Loaded { .. } | Event::Error { .. })).unwrap();
    println!("stt: {loaded:?}");
    let vad = models.join("ggml-silero-v6.2.0.bin");
    if vad.exists() {
        engine.send(&Request::LoadVad { path: vad.display().to_string() }).unwrap();
        engine.wait_for(Duration::from_secs(30), |e| matches!(e, Event::Loaded { .. } | Event::Error { .. }));
    }
    if let Some(llm) = &llm {
        engine.send(&Request::LoadLlm { path: models.join(llm).display().to_string(), use_gpu: true, n_ctx: 4096, format: ChatFormat::ChatmlNoThink }).unwrap();
        let l = engine.wait_for(Duration::from_secs(180), |e| matches!(e, Event::Loaded { .. } | Event::Error { .. })).unwrap();
        println!("llm: {l:?}");
    }

    let mut finals_ms = Vec::new();
    for (i, clip) in clips.iter().enumerate() {
        let samples = read_wav(clip);
        let id = i as u64 + 1;
        println!("\n=== {} ({:.1} s)", clip.display(), samples.len() as f32 / 16_000.0);
        engine.send(&Request::SessionStart { id, language: None, prompt: Some("Glossary: Sayzap, Rune.".into()), partials: true, accuracy: Accuracy::Fast }).unwrap();
        let start = Instant::now();
        let mut partials = 0;
        for chunk in samples.chunks(320) {
            engine.send_audio(id, chunk).unwrap();
            if realtime {
                std::thread::sleep(Duration::from_millis(20));
            }
            while let Ok(ev) = engine.events.try_recv() {
                if let Event::Partial { text, audio_ms, .. } = ev {
                    partials += 1;
                    println!("  partial @{:>5} ms audio (+{:>5} ms wall): {text}", audio_ms, start.elapsed().as_millis());
                }
            }
        }
        let released = Instant::now();
        engine.send(&Request::SessionEnd { id }).unwrap();
        let fin = engine.wait_for(Duration::from_secs(60), |e| matches!(e, Event::Final { .. } | Event::Error { id: Some(_), .. }));
        let latency = released.elapsed().as_millis();
        let Some(Event::Final { text, language, decode_ms, .. }) = fin else {
            println!("  FAILED: {fin:?}");
            continue;
        };
        finals_ms.push(latency);
        println!("  final ({partials} partials) {latency} ms after release (decode {decode_ms} ms), lang {language:?}:\n    {text}");
        let tidy = cleanup::tidy(&text, &cleanup::TidyOptions { language: language.as_deref(), ..Default::default() });
        println!("  tidy: {tidy}");
        if llm.is_some() {
            for style in [Style::Clean, Style::Email, Style::Chat, Style::Notes, Style::CodeComment] {
                // The app tidies first (fillers, stutters), then asks the model to restyle.
                let messages = prompts::build(style, &tidy, &["Sayzap".into()], language.as_deref());
                let rid = id * 100 + style as u64;
                engine.send(&Request::Rewrite { id: rid, messages, max_tokens: prompts::max_tokens(&text, style) }).unwrap();
                match engine.wait_for(Duration::from_secs(60), |e| matches!(e, Event::RewriteDone { .. } | Event::Error { id: Some(_), .. })) {
                    Some(Event::RewriteDone { text: out, ms, tokens, .. }) => {
                        let verdict = prompts::accept(&tidy, &out, style);
                        println!("  {:<13} {:>4} ms {:>3} tok {} {}", style.label(), ms, tokens, if verdict.is_some() { "OK " } else { "REJ" }, out.replace('\n', " ⏎ "));
                    }
                    other => println!("  {:<13} failed: {other:?}", style.label()),
                }
            }
        }
    }
    if !finals_ms.is_empty() {
        finals_ms.sort();
        println!("\nrelease→final latency: median {} ms, max {} ms", finals_ms[finals_ms.len() / 2], finals_ms.last().unwrap());
    }
}
