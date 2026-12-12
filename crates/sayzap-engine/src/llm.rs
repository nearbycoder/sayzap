//! Language-model worker: a small local instruct model (Qwen 3.5) for cleanup and rewrite modes.

use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::Receiver;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use sayzap_proto::{ChatFormat, ChatMessage, Event, ModelKind, Request};

use crate::{Out, threads};

pub enum Msg {
    Request(Request),
}

const BATCH: usize = 512;

/// Reusable per-model decoding scratch + KV prefix tracker so repeated rewrites with the same
/// system prompt and few-shot examples reuse the already-evaluated KV cache prefix.
struct Runner {
    batch: LlamaBatch<'static>,
    sampler: LlamaSampler,
    cached_tokens: Vec<LlamaToken>,
}

impl Runner {
    fn new() -> Self {
        Self {
            batch: LlamaBatch::new(BATCH, 1),
            sampler: LlamaSampler::greedy(),
            cached_tokens: Vec::new(),
        }
    }
}

pub fn worker(rx: Receiver<Msg>, out: Out, backend: Arc<LlamaBackend>) {
    let mut pending: Option<Request> = None;
    loop {
        let req = match pending.take() {
            Some(r) => r,
            None => match rx.recv() {
                Ok(Msg::Request(r)) => r,
                Err(_) => return,
            },
        };
        match req {
            Request::LoadLlm { path, use_gpu, n_ctx, format } => {
                let t0 = Instant::now();
                let (model, gpu) = match load(&backend, &path, use_gpu) {
                    Ok(m) => m,
                    Err(e) => {
                        out.send(&Event::Error { id: None, message: e, fatal: false });
                        continue;
                    }
                };
                let mut ctx = match new_context(&model, &backend, n_ctx) {
                    Ok(c) => c,
                    Err(e) => {
                        out.send(&Event::Error { id: None, message: e, fatal: false });
                        continue;
                    }
                };
                let mut runner = Runner::new();
                // Warm the GPU pipelines so the first real rewrite is quick.
                let _ = generate(&model, &mut ctx, &mut runner, &format_chat(format, &[ChatMessage::new("user", "Hi")]), 2);
                let info = format!("{:.1}B params, {} MB", model.n_params() as f64 / 1e9, model.size() / (1024 * 1024));
                out.send(&Event::Loaded { model: ModelKind::Llm, ms: t0.elapsed().as_millis() as u64, info, gpu });
                // Serve until asked to load something else or unload.
                loop {
                    let Ok(Msg::Request(r)) = rx.recv() else { return };
                    match r {
                        Request::Rewrite { id, messages, max_tokens } => {
                            let t0 = Instant::now();
                            let prompt = format_chat(format, &messages);
                            match generate(&model, &mut ctx, &mut runner, &prompt, max_tokens.clamp(8, 2048)) {
                                Ok((text, tokens)) => out.send(&Event::RewriteDone { id, text: strip_think(&text), ms: t0.elapsed().as_millis() as u64, tokens }),
                                Err(e) => out.send(&Event::Error { id: Some(id), message: e, fatal: false }),
                            }
                        }
                        other => {
                            pending = Some(other);
                            break;
                        }
                    }
                }
                drop(runner);
                drop(ctx);
                drop(model);
                if let Some(Request::Unload { .. }) = pending {
                    pending = None;
                    out.send(&Event::Unloaded { model: ModelKind::Llm });
                }
            }
            Request::Rewrite { id, .. } => out.send(&Event::Error { id: Some(id), message: "the cleanup model isn't loaded".into(), fatal: false }),
            Request::Unload { .. } => out.send(&Event::Unloaded { model: ModelKind::Llm }),
            other => out.log("warn", format!("llm worker ignored {other:?}")),
        }
    }
}

fn load(backend: &LlamaBackend, path: &str, use_gpu: bool) -> Result<(LlamaModel, bool), String> {
    let gpu_params = LlamaModelParams::default().with_n_gpu_layers(if use_gpu { 999 } else { 0 });
    match LlamaModel::load_from_file(backend, Path::new(path), &gpu_params) {
        Ok(m) => Ok((m, use_gpu)),
        Err(e) if use_gpu => {
            eprintln!("[engine warn] GPU load of the language model failed ({e}); retrying on the CPU");
            let cpu = LlamaModelParams::default().with_n_gpu_layers(0);
            LlamaModel::load_from_file(backend, Path::new(path), &cpu).map(|m| (m, false)).map_err(|e| format!("couldn't load the cleanup model: {e}"))
        }
        Err(e) => Err(format!("couldn't load the cleanup model: {e}")),
    }
}

fn new_context<'m>(model: &'m LlamaModel, backend: &LlamaBackend, n_ctx: u32) -> Result<LlamaContext<'m>, String> {
    let t = threads();
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(n_ctx.clamp(1024, 16384)))
        .with_n_batch(BATCH as u32)
        .with_n_threads(t)
        .with_n_threads_batch(t);
    model.new_context(backend, params).map_err(|e| format!("couldn't create the language-model context: {e}"))
}

/// Lays out the conversation for Qwen-style ChatML. Thinking is disabled by pre-filling an
/// empty think block, which is how Qwen's own template switches it off.
pub fn format_chat(format: ChatFormat, messages: &[ChatMessage]) -> String {
    let cap: usize = messages.iter().map(|m| m.role.len() + m.content.len() + 24).sum::<usize>() + 48;
    let mut s = String::with_capacity(cap);
    for m in messages {
        s.push_str("<|im_start|>");
        s.push_str(&m.role);
        s.push('\n');
        s.push_str(m.content.trim());
        s.push_str("<|im_end|>\n");
    }
    s.push_str("<|im_start|>assistant\n");
    if format == ChatFormat::ChatmlNoThink {
        s.push_str("<think>\n\n</think>\n\n");
    }
    s
}

fn strip_think(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.contains("<think>") && !trimmed.contains("<|im_end|>") {
        return trimmed.to_string();
    }
    let mut t = trimmed.to_string();
    while let Some(start) = t.find("<think>") {
        match t[start..].find("</think>") {
            Some(end) => t.replace_range(start..start + end + "</think>".len(), ""),
            None => t.truncate(start),
        }
    }
    if t.contains("<|im_end|>") {
        t = t.replace("<|im_end|>", "");
    }
    t.trim().to_string()
}

fn common_prefix_len<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

fn generate(model: &LlamaModel, ctx: &mut LlamaContext<'_>, runner: &mut Runner, prompt: &str, max_tokens: u32) -> Result<(String, u32), String> {
    let vocab = model.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), false, true);
    if tokens.is_empty() {
        return Err("empty prompt".into());
    }
    let n_ctx = ctx.n_ctx() as usize;
    if tokens.len() + 8 >= n_ctx {
        return Err(format!("the text is too long for the cleanup model ({} tokens)", tokens.len()));
    }
    // Keep the shared system+examples prefix in the KV cache whenever the memory backend supports
    // partial truncation; always re-evaluate at least the final prompt token so logits are fresh.
    let mut start = common_prefix_len(&runner.cached_tokens, &tokens).min(tokens.len() - 1);
    if start > 0 {
        let kept = matches!(ctx.clear_kv_cache_seq(Some(0), Some(start as u32), None), Ok(true));
        if !kept {
            ctx.clear_kv_cache();
            start = 0;
        }
    } else {
        ctx.clear_kv_cache();
    }
    runner.cached_tokens.clear();
    runner.sampler.reset();

    let max_new = (max_tokens as usize).min(n_ctx - tokens.len() - 1);
    let last = tokens.len() - 1;
    for (chunk_i, chunk) in tokens[start..].chunks(BATCH).enumerate() {
        runner.batch.clear();
        for (j, &tok) in chunk.iter().enumerate() {
            let pos = start + chunk_i * BATCH + j;
            runner.batch.add(tok, pos as i32, &[0], pos == last).map_err(|e| e.to_string())?;
        }
        if let Err(e) = ctx.decode(&mut runner.batch) {
            ctx.clear_kv_cache();
            return Err(format!("decode failed: {e}"));
        }
    }

    let mut out = Vec::<u8>::with_capacity(max_new * 4);
    let mut generated = Vec::<LlamaToken>::with_capacity(max_new);
    for pos in tokens.len()..tokens.len() + max_new {
        let token = runner.sampler.sample(ctx, runner.batch.n_tokens() - 1);
        runner.sampler.accept(token);
        if vocab.is_eog(token) {
            break;
        }
        vocab.token_to_piece_into(token, &mut out, false, None);
        generated.push(token);
        if looping(&generated) {
            break;
        }
        runner.batch.clear();
        runner.batch.add(token, pos as i32, &[0], true).map_err(|e| e.to_string())?;
        if let Err(e) = ctx.decode(&mut runner.batch) {
            ctx.clear_kv_cache();
            return Err(format!("decode failed: {e}"));
        }
    }
    // Record the evaluated prompt prefix (plus generated tokens) so the next rewrite can trim back
    // to the shared prefix.
    runner.cached_tokens.extend_from_slice(&tokens);
    runner.cached_tokens.extend_from_slice(&generated);
    Ok((String::from_utf8_lossy(&out).into_owned(), generated.len() as u32))
}

/// Stops degenerate repetition (the same 8+-token run three times in a row).
fn looping<T: PartialEq>(toks: &[T]) -> bool {
    for n in 8..=32 {
        if toks.len() < n * 3 {
            break;
        }
        let a = &toks[toks.len() - n..];
        let b = &toks[toks.len() - 2 * n..toks.len() - n];
        let c = &toks[toks.len() - 3 * n..toks.len() - 2 * n];
        if a == b && b == c {
            return true;
        }
    }
    false
}

pub fn cli_rewrite(backend: &LlamaBackend, args: &[String], text: &str) -> i32 {
    let Some(path) = crate::flag(args, "--llm") else {
        eprintln!("--llm <model.gguf> required");
        return 2;
    };
    let use_gpu = !args.iter().any(|a| a == "--cpu");
    let t0 = Instant::now();
    let (model, gpu) = match load(backend, &path, use_gpu) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if args.iter().any(|a| a == "--show-template") {
        println!("chat template:\n{}", model.meta_val_str("tokenizer.chat_template").unwrap_or_default());
    }
    let mut ctx = new_context(&model, backend, 4096).expect("ctx");
    let mut runner = Runner::new();
    println!("loaded in {} ms (gpu {gpu})", t0.elapsed().as_millis());
    let system = crate::flag(args, "--system").unwrap_or_else(|| {
        "Clean up this dictated text: fix punctuation and capitalization, remove filler words (um, uh) and false starts, keep the wording. Output only the cleaned text.".into()
    });
    let messages = [ChatMessage::new("system", system), ChatMessage::new("user", text)];
    let prompt = format_chat(ChatFormat::ChatmlNoThink, &messages);
    let _ = generate(&model, &mut ctx, &mut runner, &prompt, 2);
    let t1 = Instant::now();
    match generate(&model, &mut ctx, &mut runner, &prompt, 512) {
        Ok((out, n)) => {
            let ms = t1.elapsed().as_millis();
            println!("{n} tokens in {ms} ms ({:.1} tok/s)\n{}", n as f32 * 1000.0 / ms.max(1) as f32, strip_think(&out));
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chatml_layout_disables_thinking() {
        let p = format_chat(ChatFormat::ChatmlNoThink, &[ChatMessage::new("system", "S"), ChatMessage::new("user", " hi ")]);
        assert_eq!(p, "<|im_start|>system\nS<|im_end|>\n<|im_start|>user\nhi<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n");
    }

    #[test]
    fn think_blocks_are_removed() {
        assert_eq!(strip_think("<think>\nhmm\n</think>\n\nHello."), "Hello.");
        assert_eq!(strip_think("Hello.<|im_end|>"), "Hello.");
        assert_eq!(strip_think("<think>never closed"), "");
        assert_eq!(strip_think("  Plain text.  "), "Plain text.");
    }

    #[test]
    fn detects_loops_and_common_prefix() {
        let mut v: Vec<u32> = (0..10).collect();
        assert!(!looping(&v));
        let unit: Vec<u32> = (100..110).collect();
        for _ in 0..3 {
            v.extend(&unit);
        }
        assert!(looping(&v));
        assert_eq!(common_prefix_len(&[1, 2, 3, 4], &[1, 2, 9]), 2);
        assert_eq!(common_prefix_len(&[1, 2], &[3, 4]), 0);
    }
}
