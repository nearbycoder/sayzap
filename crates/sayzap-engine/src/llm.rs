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
/// Sequence 0 holds the active request; sequence 1 caches the static system + few-shot prefix.
/// Using two unified sequences with `copy_kv_cache_seq(1, 0)` works on both attention-only and
/// hybrid recurrent/DeltaNet architectures (Qwen 3.5), where partial `seq_rm` is unsupported.
const SEQ_ACTIVE: i32 = 0;
const SEQ_PREFIX: i32 = 1;

/// Reusable per-model decoding scratch + static prefix cache (`SEQ_PREFIX`) so repeated rewrites
/// with the same system prompt and few-shot examples skip re-evaluating ~400-550 prefix tokens.
struct Runner {
    batch: LlamaBatch<'static>,
    sampler: LlamaSampler,
    prefix_str: String,
    prefix_len: usize,
}

impl Runner {
    fn new() -> Self {
        Self {
            batch: LlamaBatch::new(BATCH, 1),
            sampler: LlamaSampler::greedy(),
            prefix_str: String::new(),
            prefix_len: 0,
        }
    }

    fn invalidate_prefix(&mut self) {
        self.prefix_str.clear();
        self.prefix_len = 0;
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
                let _ = generate(&model, &mut ctx, &mut runner, format, &[ChatMessage::new("user", "Hi")], 2, true);
                let info = format!("{:.1}B params, {} MB", model.n_params() as f64 / 1e9, model.size() / (1024 * 1024));
                out.send(&Event::Loaded { model: ModelKind::Llm, ms: t0.elapsed().as_millis() as u64, info, gpu });
                // Serve until asked to load something else or unload.
                loop {
                    let Ok(Msg::Request(r)) = rx.recv() else { return };
                    match r {
                        Request::Rewrite { id, messages, max_tokens } => {
                            let t0 = Instant::now();
                            match generate(&model, &mut ctx, &mut runner, format, &messages, max_tokens.clamp(8, 2048), false) {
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
        .with_n_seq_max(2)
        .with_kv_unified(true)
        .with_n_threads(t)
        .with_n_threads_batch(t);
    model.new_context(backend, params).map_err(|e| format!("couldn't create the language-model context: {e}"))
}

fn push_chat_message(s: &mut String, m: &ChatMessage) {
    s.push_str("<|im_start|>");
    s.push_str(&m.role);
    s.push('\n');
    s.push_str(m.content.trim());
    s.push_str("<|im_end|>\n");
}

fn push_assistant_prefix(s: &mut String, format: ChatFormat) {
    s.push_str("<|im_start|>assistant\n");
    if format == ChatFormat::ChatmlNoThink {
        s.push_str("<think>\n\n</think>\n\n");
    }
}

/// Lays out the conversation for Qwen-style ChatML. Thinking is disabled by pre-filling an
/// empty think block, which is how Qwen's own template switches it off.
#[cfg_attr(not(test), allow(dead_code))]
pub fn format_chat(format: ChatFormat, messages: &[ChatMessage]) -> String {
    let cap: usize = messages.iter().map(|m| m.role.len() + m.content.len() + 24).sum::<usize>() + 48;
    let mut s = String::with_capacity(cap);
    for m in messages {
        push_chat_message(&mut s, m);
    }
    push_assistant_prefix(&mut s, format);
    s
}

/// Splits a multi-message prompt into `(static_prefix, dynamic_suffix)` at the final `<|im_end|>\n`
/// message boundary so `static_prefix` can stay hot in `SEQ_PREFIX` across dictations.
fn split_chat(format: ChatFormat, messages: &[ChatMessage]) -> (String, String) {
    if messages.len() <= 1 {
        return (String::new(), format_chat(format, messages));
    }
    let (prefix_msgs, last_msg) = messages.split_at(messages.len() - 1);
    let prefix_cap: usize = prefix_msgs.iter().map(|m| m.role.len() + m.content.len() + 24).sum();
    let mut prefix = String::with_capacity(prefix_cap);
    for m in prefix_msgs {
        push_chat_message(&mut prefix, m);
    }
    let last = &last_msg[0];
    let mut suffix = String::with_capacity(last.role.len() + last.content.len() + 64);
    push_chat_message(&mut suffix, last);
    push_assistant_prefix(&mut suffix, format);
    (prefix, suffix)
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

fn decode_chunked(ctx: &mut LlamaContext<'_>, batch: &mut LlamaBatch<'_>, tokens: &[LlamaToken], start_pos: usize, seq_id: i32, logits_last: bool) -> Result<(), String> {
    let last_idx = tokens.len().saturating_sub(1);
    for (chunk_i, chunk) in tokens.chunks(BATCH).enumerate() {
        batch.clear();
        for (j, &tok) in chunk.iter().enumerate() {
            let idx = chunk_i * BATCH + j;
            let pos = start_pos + idx;
            batch.add(tok, pos as i32, &[seq_id], logits_last && idx == last_idx).map_err(|e| e.to_string())?;
        }
        ctx.decode(batch).map_err(|e| format!("decode failed: {e}"))?;
    }
    Ok(())
}

fn generate(
    model: &LlamaModel,
    ctx: &mut LlamaContext<'_>,
    runner: &mut Runner,
    format: ChatFormat,
    messages: &[ChatMessage],
    max_tokens: u32,
    allow_truncation: bool,
) -> Result<(String, u32), String> {
    if messages.is_empty() {
        return Err("empty prompt".into());
    }
    let vocab = model.vocab();
    let n_ctx = ctx.n_ctx() as usize;
    let (prefix_str, suffix_str) = split_chat(format, messages);
    let suffix_tokens = vocab.tokenize(suffix_str.as_bytes(), false, true);
    if suffix_tokens.is_empty() {
        return Err("empty prompt".into());
    }

    let prefix_len = if prefix_str.is_empty() {
        let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
        0
    } else if runner.prefix_len > 0 && runner.prefix_str == prefix_str {
        // Fast path: static system + few-shot prefix is already evaluated in SEQ_PREFIX.
        if runner.prefix_len + suffix_tokens.len() + 8 >= n_ctx {
            return Err(format!("the text is too long for the cleanup model ({} tokens)", runner.prefix_len + suffix_tokens.len()));
        }
        let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
        ctx.copy_kv_cache_seq(SEQ_PREFIX, SEQ_ACTIVE, None, None).map_err(|e| format!("kv copy failed: {e}"))?;
        runner.prefix_len
    } else {
        let prefix_tokens = vocab.tokenize(prefix_str.as_bytes(), false, true);
        let total = prefix_tokens.len() + suffix_tokens.len();
        if total + 8 >= n_ctx {
            return Err(format!("the text is too long for the cleanup model ({total} tokens)"));
        }
        ctx.clear_kv_cache();
        runner.invalidate_prefix();
        if !prefix_tokens.is_empty() {
            if let Err(e) = decode_chunked(ctx, &mut runner.batch, &prefix_tokens, 0, SEQ_PREFIX, false) {
                ctx.clear_kv_cache();
                return Err(e);
            }
            runner.prefix_str = prefix_str;
            runner.prefix_len = prefix_tokens.len();
            ctx.copy_kv_cache_seq(SEQ_PREFIX, SEQ_ACTIVE, None, None).map_err(|e| format!("kv copy failed: {e}"))?;
        }
        prefix_tokens.len()
    };

    let total_prompt = prefix_len + suffix_tokens.len();
    if total_prompt + 8 >= n_ctx {
        let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
        return Err(format!("the text is too long for the cleanup model ({total_prompt} tokens)"));
    }

    runner.sampler.reset();
    if let Err(e) = decode_chunked(ctx, &mut runner.batch, &suffix_tokens, prefix_len, SEQ_ACTIVE, true) {
        let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
        return Err(e);
    }

    let max_new = (max_tokens as usize).min(n_ctx - total_prompt - 1);
    let mut out = Vec::<u8>::with_capacity(max_new * 4);
    let mut generated = Vec::<LlamaToken>::with_capacity(max_new);
    let mut hit_eog = false;
    for i in 0..max_new {
        let token = runner.sampler.sample(ctx, runner.batch.n_tokens() - 1);
        runner.sampler.accept(token);
        if vocab.is_eog(token) {
            hit_eog = true;
            break;
        }
        vocab.token_to_piece_into(token, &mut out, false, None);
        generated.push(token);
        if looping(&generated) {
            let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
            return Err("cleanup model entered a repetition loop".into());
        }
        // Skip the trailing decode on the final token — its logits will never be sampled.
        if i + 1 < max_new {
            runner.batch.clear();
            runner.batch.add(token, (total_prompt + i) as i32, &[SEQ_ACTIVE], true).map_err(|e| e.to_string())?;
            if let Err(e) = ctx.decode(&mut runner.batch) {
                let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
                return Err(format!("decode failed: {e}"));
            }
        }
    }
    if !hit_eog && !allow_truncation {
        let _ = ctx.clear_kv_cache_seq(Some(SEQ_ACTIVE as u32), None, None);
        return Err("cleanup output hit the token limit before finishing".into());
    }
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
    let _ = generate(&model, &mut ctx, &mut runner, ChatFormat::ChatmlNoThink, &messages, 2, true);
    let t1 = Instant::now();
    match generate(&model, &mut ctx, &mut runner, ChatFormat::ChatmlNoThink, &messages, 512, false) {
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
        let msgs = [ChatMessage::new("system", "S"), ChatMessage::new("user", " hi ")];
        let p = format_chat(ChatFormat::ChatmlNoThink, &msgs);
        assert_eq!(p, "<|im_start|>system\nS<|im_end|>\n<|im_start|>user\nhi<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n");
        let (prefix, suffix) = split_chat(ChatFormat::ChatmlNoThink, &msgs);
        assert_eq!(format!("{prefix}{suffix}"), p);
        assert_eq!(prefix, "<|im_start|>system\nS<|im_end|>\n");
    }

    #[test]
    fn split_chat_matches_format_chat_with_few_shots() {
        let msgs = [
            ChatMessage::new("system", "sys"),
            ChatMessage::new("user", "u1"),
            ChatMessage::new("assistant", "a1"),
            ChatMessage::new("user", "u2"),
        ];
        let (prefix, suffix) = split_chat(ChatFormat::ChatmlNoThink, &msgs);
        assert_eq!(format!("{prefix}{suffix}"), format_chat(ChatFormat::ChatmlNoThink, &msgs));
        assert!(prefix.ends_with("<|im_end|>\n"));
        assert!(suffix.starts_with("<|im_start|>user\nu2"));
    }

    #[test]
    fn think_blocks_are_removed() {
        assert_eq!(strip_think("<think>\nhmm\n</think>\n\nHello."), "Hello.");
        assert_eq!(strip_think("Hello.<|im_end|>"), "Hello.");
        assert_eq!(strip_think("<think>never closed"), "");
        assert_eq!(strip_think("  Plain text.  "), "Plain text.");
    }

    #[test]
    fn detects_loops() {
        let mut v: Vec<u32> = (0..10).collect();
        assert!(!looping(&v));
        let unit: Vec<u32> = (100..110).collect();
        for _ in 0..3 {
            v.extend(&unit);
        }
        assert!(looping(&v));
    }
}
