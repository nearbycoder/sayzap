//! The app ↔ engine protocol.
//!
//! The engine is a sidecar process (`sayzap-engine`) that owns the speech and language models,
//! so a GPU driver fault or an out-of-memory abort can't take the tray app down with it. They
//! talk over the engine's stdin/stdout with length-prefixed frames:
//!
//! ```text
//! u32 little-endian length (of kind + payload) | u8 kind | payload
//! kind 0: JSON (`Request` app→engine, `Event` engine→app)
//! kind 1: audio — u64 LE session id, then 16 kHz mono f32 LE samples (app→engine only)
//! ```

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// Bumped on any incompatible change; the app refuses an engine with another number.
pub const PROTOCOL: u32 = 1;
/// Frames bigger than this are refused (protects against a desynchronized stream).
pub const MAX_FRAME: usize = 64 * 1024 * 1024;

pub const KIND_JSON: u8 = 0;
pub const KIND_AUDIO: u8 = 1;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Accuracy {
    /// Greedy decoding — lowest latency.
    #[default]
    Fast,
    /// Beam search (5) — slower, slightly more accurate.
    Best,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Stt,
    Vad,
    Llm,
}

/// How to lay out a chat for the language model.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChatFormat {
    /// `<|im_start|>role\n…<|im_end|>` with an empty `<think></think>` block (Qwen 3/3.5).
    #[default]
    ChatmlNoThink,
    /// Plain ChatML.
    Chatml,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn new(role: &str, content: impl Into<String>) -> Self {
        Self { role: role.into(), content: content.into() }
    }
}

/// App → engine.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Hello { protocol: u32 },
    LoadStt { path: String, use_gpu: bool, flash_attn: bool },
    LoadVad { path: String },
    LoadLlm { path: String, use_gpu: bool, n_ctx: u32, format: ChatFormat },
    Unload { model: ModelKind },
    /// Starts collecting audio for a dictation. `language: None` = auto-detect.
    SessionStart {
        id: u64,
        language: Option<String>,
        /// Vocabulary/style hint passed to whisper as its initial prompt.
        prompt: Option<String>,
        partials: bool,
        accuracy: Accuracy,
    },
    /// The user let go: run the final decode on everything collected.
    SessionEnd { id: u64 },
    SessionCancel { id: u64 },
    /// One-shot chat completion for cleanup/rewrite.
    Rewrite { id: u64, messages: Vec<ChatMessage>, max_tokens: u32 },
    /// Transcribes a 16-bit/32-bit WAV file (tests, benchmarks, "try a file").
    TranscribeFile { id: u64, path: String, language: Option<String>, accuracy: Accuracy },
    /// Times the loaded speech model on `seconds` of synthetic audio.
    Bench { id: u64, seconds: f32 },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Device {
    pub name: String,
    pub description: String,
    /// "gpu", "igpu", "cpu", "accel"
    pub kind: String,
    pub backend: String,
    pub memory_total_mb: u64,
    pub memory_free_mb: u64,
}

/// Engine → app.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Ready {
        protocol: u32,
        engine_version: String,
        whisper_version: String,
        devices: Vec<Device>,
        /// e.g. "Metal", "Vulkan", or None for CPU only.
        gpu_backend: Option<String>,
        threads: u32,
    },
    Loaded { model: ModelKind, ms: u64, info: String, gpu: bool },
    Unloaded { model: ModelKind },
    Partial { id: u64, text: String, audio_ms: u64 },
    Final {
        id: u64,
        text: String,
        language: Option<String>,
        audio_ms: u64,
        decode_ms: u64,
        /// False when voice-activity detection found no speech (nothing was decoded).
        speech: bool,
    },
    RewriteDone { id: u64, text: String, ms: u64, tokens: u32 },
    BenchDone { id: u64, audio_ms: u64, decode_ms: u64, realtime_factor: f32 },
    Error { id: Option<u64>, message: String, fatal: bool },
    Log { level: String, message: String },
}

/// A decoded frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Json(Vec<u8>),
    Audio { session: u64, samples: Vec<f32> },
}

pub fn write_json<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    // Reserve 5 bytes upfront (u32 len + u8 kind) so header and payload serialize into one buffer
    // and go out in a single write syscall.
    let mut buf = Vec::with_capacity(128);
    buf.extend_from_slice(&[0u8; 5]);
    serde_json::to_writer(&mut buf, msg).map_err(io::Error::other)?;
    let frame_len = buf.len() - 4;
    if frame_len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("json frame too large: {frame_len}")));
    }
    buf[..4].copy_from_slice(&(frame_len as u32).to_le_bytes());
    buf[4] = KIND_JSON;
    w.write_all(&buf)?;
    w.flush()
}

pub fn write_audio<W: Write>(w: &mut W, session: u64, samples: &[f32]) -> io::Result<()> {
    let payload_bytes = samples.len().checked_mul(4).and_then(|n| n.checked_add(9)).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "audio frame length overflow")
    })?;
    if payload_bytes > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("audio frame too large: {payload_bytes}")));
    }
    let mut header = [0u8; 13];
    header[..4].copy_from_slice(&(payload_bytes as u32).to_le_bytes());
    header[4] = KIND_AUDIO;
    header[5..13].copy_from_slice(&session.to_le_bytes());
    // Use a stack buffer for typical 20 ms chunks (320 samples = 1,280 B) to avoid per-frame
    // heap allocations on the audio path, falling back to a chunked stack buffer for larger slices.
    const STACK_SAMPLES: usize = 512;
    if samples.len() <= STACK_SAMPLES {
        let mut stack = [0u8; 13 + STACK_SAMPLES * 4];
        stack[..13].copy_from_slice(&header);
        for (dst, s) in stack[13..13 + samples.len() * 4].as_chunks_mut::<4>().0.iter_mut().zip(samples) {
            *dst = s.to_le_bytes();
        }
        w.write_all(&stack[..13 + samples.len() * 4])?;
    } else {
        let mut buf = Vec::with_capacity(4 + payload_bytes);
        buf.extend_from_slice(&header);
        for s in samples {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        w.write_all(&buf)?;
    }
    w.flush()
}

/// Reads one frame; `Ok(None)` on a clean EOF.
pub fn read_frame<R: Read>(r: &mut R) -> io::Result<Option<Frame>> {
    let mut header = [0u8; 4];
    match r.read_exact(&mut header) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("bad frame length {len}")));
    }
    let mut kind = [0u8; 1];
    r.read_exact(&mut kind)?;
    let payload_len = len - 1;
    match kind[0] {
        KIND_JSON => {
            let mut body = vec![0u8; payload_len];
            r.read_exact(&mut body)?;
            Ok(Some(Frame::Json(body)))
        }
        KIND_AUDIO => {
            if payload_len < 8 || !(payload_len - 8).is_multiple_of(4) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "bad audio frame"));
            }
            let mut sess = [0u8; 8];
            r.read_exact(&mut sess)?;
            let session = u64::from_le_bytes(sess);
            let sample_bytes = payload_len - 8;
            let sample_count = sample_bytes / 4;
            let mut raw = vec![0u8; sample_bytes];
            r.read_exact(&mut raw)?;
            let mut samples = Vec::with_capacity(sample_count);
            for chunk in raw.as_chunks::<4>().0 {
                samples.push(f32::from_le_bytes(*chunk));
            }
            Ok(Some(Frame::Audio { session, samples }))
        }
        k => Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown frame kind {k}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let mut buf = Vec::new();
        write_json(&mut buf, &Request::Hello { protocol: PROTOCOL }).unwrap();
        write_audio(&mut buf, 7, &[0.5, -0.25, 1.0]).unwrap();
        write_json(&mut buf, &Event::Partial { id: 7, text: "héllo".into(), audio_ms: 900 }).unwrap();
        let mut r = &buf[..];
        let Some(Frame::Json(j)) = read_frame(&mut r).unwrap() else { panic!() };
        assert_eq!(serde_json::from_slice::<Request>(&j).unwrap(), Request::Hello { protocol: PROTOCOL });
        assert_eq!(read_frame(&mut r).unwrap(), Some(Frame::Audio { session: 7, samples: vec![0.5, -0.25, 1.0] }));
        let Some(Frame::Json(j)) = read_frame(&mut r).unwrap() else { panic!() };
        assert_eq!(serde_json::from_slice::<Event>(&j).unwrap(), Event::Partial { id: 7, text: "héllo".into(), audio_ms: 900 });
        assert_eq!(read_frame(&mut r).unwrap(), None);
    }

    #[test]
    fn json_shape_is_stable() {
        let s = serde_json::to_string(&Request::SessionStart {
            id: 1,
            language: None,
            prompt: Some("Sayzap".into()),
            partials: true,
            accuracy: Accuracy::Fast,
        })
        .unwrap();
        assert_eq!(s, r#"{"type":"session_start","id":1,"language":null,"prompt":"Sayzap","partials":true,"accuracy":"fast"}"#);
    }

    #[test]
    fn rejects_garbage() {
        let mut r: &[u8] = &[0, 0, 0, 0];
        assert!(read_frame(&mut r).is_err());
        let mut r: &[u8] = &[2, 0, 0, 0, 9, 9];
        assert!(read_frame(&mut r).is_err());
    }
}
