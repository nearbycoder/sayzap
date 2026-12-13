//! whisper.cpp v1.9.6 bindings plus a small safe wrapper, built against llama-cpp-sys-2's ggml.

#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case, dead_code, clippy::all)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Arc;

// Keep llama-cpp-sys-2 (and so ggml) linked after this crate's archive.
extern crate llama_cpp_sys_2;

#[allow(unsafe_op_in_unsafe_fn)]
pub mod sys {
    include!("bindings.rs");
}

/// Whisper's expected sample rate.
pub const SAMPLE_RATE: usize = 16_000;

/// A loaded model. Owns the weights; transcriptions run on [`State`]s made from it.
pub struct Context {
    ptr: *mut sys::whisper_context,
}

// The context is immutable after loading and whisper.cpp documents it as shareable between
// states on different threads; each `State` is used from one thread at a time.
unsafe impl Send for Context {}
unsafe impl Sync for Context {}

/// Options for loading a model.
#[derive(Clone, Debug)]
pub struct LoadOptions {
    pub use_gpu: bool,
    pub flash_attn: bool,
    pub gpu_device: i32,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self { use_gpu: true, flash_attn: true, gpu_device: 0 }
    }
}

impl Context {
    /// Loads a ggml whisper model file.
    pub fn load(path: &Path, opts: &LoadOptions) -> Result<Self, String> {
        let cpath = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "model path contains NUL".to_string())?;
        // SAFETY: plain FFI calls with a valid C string; the returned pointer is checked.
        unsafe {
            let mut params = sys::whisper_context_default_params();
            params.use_gpu = opts.use_gpu;
            params.flash_attn = opts.flash_attn;
            params.gpu_device = opts.gpu_device;
            let ptr = sys::whisper_init_from_file_with_params_no_state(cpath.as_ptr(), params);
            if ptr.is_null() {
                return Err(format!("couldn't load the speech model at {}", path.display()));
            }
            Ok(Self { ptr })
        }
    }

    /// A fresh decoding state (KV caches, mel buffers). It keeps the context alive.
    pub fn new_state(self: &Arc<Self>) -> Result<State, String> {
        // SAFETY: `self.ptr` is a live context, kept alive by the Arc the state holds.
        let ptr = unsafe { sys::whisper_init_state(self.ptr) };
        if ptr.is_null() {
            return Err("couldn't allocate a speech decoding state (out of memory?)".into());
        }
        Ok(State { ptr, ctx: Arc::clone(self) })
    }

    pub fn is_multilingual(&self) -> bool {
        // SAFETY: live context.
        unsafe { sys::whisper_is_multilingual(self.ptr) != 0 }
    }

    /// e.g. "large", "small".
    pub fn model_type(&self) -> String {
        // SAFETY: live context; whisper returns a static string.
        unsafe { cstr(sys::whisper_model_type_readable(self.ptr)) }
    }

    /// Tokenizes a prompt string once against the loaded whisper vocabulary so repeated `full`
    /// calls can pass `prompt_tokens` directly without recompiling whisper.cpp's internal regex.
    pub fn tokenize(&self, text: &str) -> Vec<i32> {
        if text.is_empty() {
            return Vec::new();
        }
        let ctext = if text.as_bytes().contains(&0) {
            CString::new(text.replace('\0', "")).unwrap_or_default()
        } else {
            CString::new(text).unwrap_or_default()
        };
        let mut buf = vec![0 as sys::whisper_token; text.len().max(16) + 16];
        // SAFETY: `self.ptr` is live, `ctext` is NUL-terminated, and `buf` has `buf.len()` slots.
        unsafe {
            let mut n = sys::whisper_tokenize(self.ptr, ctext.as_ptr(), buf.as_mut_ptr(), buf.len().min(i32::MAX as usize) as i32);
            if n < 0 {
                let needed = (-n) as usize;
                buf.resize(needed, 0);
                n = sys::whisper_tokenize(self.ptr, ctext.as_ptr(), buf.as_mut_ptr(), needed.min(i32::MAX as usize) as i32);
            }
            if n <= 0 {
                return Vec::new();
            }
            buf.truncate(n as usize);
            buf
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: we own the context; all states borrowed it and are gone by now.
        unsafe { sys::whisper_free(self.ptr) }
    }
}

/// One decoding state. Not shareable across threads concurrently.
pub struct State {
    ptr: *mut sys::whisper_state,
    ctx: Arc<Context>,
}

unsafe impl Send for State {}

/// One decoded segment.
#[derive(Clone, Debug, Default)]
pub struct Segment {
    pub text: String,
    pub t0_ms: i64,
    pub t1_ms: i64,
    pub no_speech_prob: f32,
}

/// Decoding options for one `full` run.
#[derive(Clone, Debug)]
pub struct Params {
    /// `None` = auto-detect.
    pub language: Option<String>,
    pub detect_only: bool,
    pub translate: bool,
    pub threads: i32,
    pub beam_size: i32,
    pub initial_prompt: Option<String>,
    /// Pre-tokenized prompt tokens (from [`Context::tokenize`]). When non-empty, passed directly
    /// to whisper.cpp so `whisper_full_with_state` skips re-tokenizing `initial_prompt`.
    pub prompt_tokens: Option<Vec<i32>>,
    pub single_segment: bool,
    pub no_context: bool,
    /// 0 = model default (1500); smaller speeds up the encoder for short clips.
    pub audio_ctx: i32,
    pub temperature_fallback: bool,
    pub no_speech_threshold: f32,
    pub suppress_non_speech: bool,
    pub max_tokens: i32,
    pub vad_model: Option<String>,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            language: None,
            detect_only: false,
            translate: false,
            threads: 4,
            beam_size: 0,
            initial_prompt: None,
            prompt_tokens: None,
            single_segment: false,
            no_context: true,
            audio_ctx: 0,
            temperature_fallback: true,
            no_speech_threshold: 0.6,
            suppress_non_speech: true,
            max_tokens: 0,
            vad_model: None,
        }
    }
}

/// Checked by whisper between decoder steps; set it to abandon a run early.
#[derive(Clone, Default)]
pub struct AbortFlag(Arc<AtomicBool>);

impl AbortFlag {
    pub fn set(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn clear(&self) {
        self.0.store(false, Ordering::Release);
    }
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

unsafe extern "C" fn abort_cb(data: *mut c_void) -> bool {
    // SAFETY: `data` points at the AtomicBool inside an `AbortFlag` kept alive across `full`.
    let flag = unsafe { &*(data as *const AtomicBool) };
    flag.load(Ordering::Relaxed)
}

unsafe extern "C" fn encoder_begin_cb(_ctx: *mut sys::whisper_context, _state: *mut sys::whisper_state, data: *mut c_void) -> bool {
    // Returning false skips the encoder (and so the whole run) when aborted before it starts.
    // SAFETY: as above.
    let flag = unsafe { &*(data as *const AtomicBool) };
    !flag.load(Ordering::Relaxed)
}

/// Why a run produced nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    Aborted,
    Failed(i32),
}

impl State {
    pub fn is_multilingual(&self) -> bool {
        self.ctx.is_multilingual()
    }

    pub fn tokenize(&self, text: &str) -> Vec<i32> {
        self.ctx.tokenize(text)
    }

    /// Runs the full pipeline (mel → encoder → decoder) on 16 kHz mono f32 samples.
    pub fn full(&mut self, params: &Params, samples: &[f32], abort: &AbortFlag) -> Result<(), RunError> {
        // Reject empty audio so whisper.cpp never skips pcm_to_mel and replays a stale mel buffer.
        if samples.is_empty() {
            return Err(RunError::Failed(-2));
        }
        let Ok(n_samples) = i32::try_from(samples.len()) else {
            return Err(RunError::Failed(-1));
        };
        let lang = params.language.as_deref().map(|l| CString::new(l).unwrap_or_default());
        let prompt_tokens = params.prompt_tokens.as_deref().filter(|t| !t.is_empty());
        let prompt = if prompt_tokens.is_some() {
            None
        } else {
            params.initial_prompt.as_deref().filter(|p| !p.is_empty()).map(|p| {
                if p.as_bytes().contains(&0) {
                    CString::new(p.replace('\0', "")).unwrap_or_default()
                } else {
                    CString::new(p).unwrap_or_default()
                }
            })
        };
        let vad_model = params.vad_model.as_deref().map(|p| CString::new(p).unwrap_or_default());
        // SAFETY: the C strings, the abort flag and `samples` all outlive the call; whisper only
        // reads them during `whisper_full_with_state`.
        let rc = unsafe {
            let strategy = if params.beam_size > 1 {
                sys::whisper_sampling_strategy::WHISPER_SAMPLING_BEAM_SEARCH
            } else {
                sys::whisper_sampling_strategy::WHISPER_SAMPLING_GREEDY
            };
            let mut p = sys::whisper_full_default_params(strategy);
            p.n_threads = params.threads.max(1);
            p.translate = params.translate;
            p.no_context = params.no_context;
            p.no_timestamps = true;
            p.single_segment = params.single_segment;
            p.print_special = false;
            p.print_progress = false;
            p.print_realtime = false;
            p.print_timestamps = false;
            p.suppress_blank = true;
            p.suppress_nst = params.suppress_non_speech;
            p.no_speech_thold = params.no_speech_threshold;
            p.detect_language = params.detect_only;
            p.language = match &lang {
                Some(l) => l.as_ptr(),
                None => c"auto".as_ptr(),
            };
            if let Some(toks) = prompt_tokens {
                p.prompt_tokens = toks.as_ptr();
                p.prompt_n_tokens = toks.len().min(i32::MAX as usize) as i32;
            } else if let Some(prompt) = &prompt {
                p.initial_prompt = prompt.as_ptr();
            }
            if params.audio_ctx > 0 {
                p.audio_ctx = params.audio_ctx;
            }
            if params.max_tokens > 0 {
                p.max_tokens = params.max_tokens;
            }
            if params.beam_size > 1 {
                p.beam_search.beam_size = params.beam_size;
            } else {
                p.greedy.best_of = 1;
            }
            if !params.temperature_fallback {
                p.temperature_inc = 0.0;
            }
            if let Some(vad) = &vad_model {
                p.vad = true;
                p.vad_model_path = vad.as_ptr();
                p.vad_params = sys::whisper_vad_default_params();
                p.vad_params.min_silence_duration_ms = 300;
                p.vad_params.speech_pad_ms = 120;
            }
            let flag_ptr = Arc::as_ptr(&abort.0) as *mut c_void;
            p.abort_callback = Some(abort_cb);
            p.abort_callback_user_data = flag_ptr;
            p.encoder_begin_callback = Some(encoder_begin_cb);
            p.encoder_begin_callback_user_data = flag_ptr;
            sys::whisper_full_with_state(self.ctx.ptr, self.ptr, p, samples.as_ptr(), n_samples)
        };
        if abort.is_set() {
            return Err(RunError::Aborted);
        }
        if rc != 0 {
            return Err(RunError::Failed(rc));
        }
        Ok(())
    }

    /// Segments from the last `full` run.
    pub fn segments(&self) -> Vec<Segment> {
        // SAFETY: live state; text pointers are valid until the next run, and we copy them.
        unsafe {
            let n = sys::whisper_full_n_segments_from_state(self.ptr);
            (0..n)
                .map(|i| Segment {
                    text: cstr(sys::whisper_full_get_segment_text_from_state(self.ptr, i)),
                    t0_ms: sys::whisper_full_get_segment_t0_from_state(self.ptr, i) * 10,
                    t1_ms: sys::whisper_full_get_segment_t1_from_state(self.ptr, i) * 10,
                    no_speech_prob: sys::whisper_full_get_segment_no_speech_prob_from_state(self.ptr, i),
                })
                .collect()
        }
    }

    /// Language detected (or forced) in the last run, as an ISO code like "en".
    pub fn language(&self) -> Option<String> {
        // SAFETY: live state; lang strings are static.
        unsafe {
            let id = sys::whisper_full_lang_id_from_state(self.ptr);
            if id < 0 {
                return None;
            }
            let s = sys::whisper_lang_str(id);
            (!s.is_null()).then(|| cstr(s))
        }
    }

    /// Detects the spoken language from the first 30 s of `samples`. Returns (code, probability).
    pub fn detect_language(&mut self, samples: &[f32], threads: i32) -> Option<(String, f32)> {
        if samples.is_empty() {
            return None;
        }
        let threads = threads.max(1);
        let cap = samples.len().min(SAMPLE_RATE * 30);
        let n_samples = i32::try_from(cap).ok()?;
        // SAFETY: live context/state; `probs` has room for every language id.
        unsafe {
            if sys::whisper_pcm_to_mel_with_state(self.ctx.ptr, self.ptr, samples.as_ptr(), n_samples, threads) != 0 {
                return None;
            }
            let n = (sys::whisper_lang_max_id() + 1) as usize;
            let mut probs = vec![0f32; n];
            let id = sys::whisper_lang_auto_detect_with_state(self.ctx.ptr, self.ptr, 0, threads, probs.as_mut_ptr());
            if id < 0 {
                return None;
            }
            let p = probs.get(id as usize).copied().unwrap_or(0.0);
            Some((cstr(sys::whisper_lang_str(id)), p))
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: we own the state.
        unsafe { sys::whisper_free_state(self.ptr) }
    }
}

/// Silero voice-activity detector (ggml port, ~1 MB) bundled with whisper.cpp.
pub struct Vad {
    ptr: *mut sys::whisper_vad_context,
}

unsafe impl Send for Vad {}

impl Vad {
    pub fn load(path: &Path, threads: i32) -> Result<Self, String> {
        let cpath = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "bad path".to_string())?;
        // SAFETY: plain FFI with checked result. VAD is tiny; keep it on the CPU so it never
        // competes with the GPU for the main model.
        unsafe {
            let mut params = sys::whisper_vad_default_context_params();
            params.n_threads = threads.max(1);
            params.use_gpu = false;
            let ptr = sys::whisper_vad_init_from_file_with_params(cpath.as_ptr(), params);
            if ptr.is_null() {
                return Err(format!("couldn't load the voice-activity model at {}", path.display()));
            }
            Ok(Self { ptr })
        }
    }

    /// Speech spans in `samples` as (start_ms, end_ms).
    pub fn speech_segments(&mut self, samples: &[f32]) -> Vec<(i64, i64)> {
        let Ok(n_samples) = i32::try_from(samples.len()) else {
            return Vec::new();
        };
        // SAFETY: live VAD context; the segments object is freed before returning.
        unsafe {
            let mut params = sys::whisper_vad_default_params();
            params.min_silence_duration_ms = 300;
            params.speech_pad_ms = 120;
            params.min_speech_duration_ms = 150;
            let segs = sys::whisper_vad_segments_from_samples(self.ptr, params, samples.as_ptr(), n_samples);
            if segs.is_null() {
                return Vec::new();
            }
            let n = sys::whisper_vad_segments_n_segments(segs);
            let out = (0..n)
                .map(|i| {
                    // Segment times are in centiseconds.
                    let t0 = sys::whisper_vad_segments_get_segment_t0(segs, i);
                    let t1 = sys::whisper_vad_segments_get_segment_t1(segs, i);
                    ((t0 * 10.0) as i64, (t1 * 10.0) as i64)
                })
                .collect();
            sys::whisper_vad_free_segments(segs);
            out
        }
    }
}

impl Drop for Vad {
    fn drop(&mut self) {
        // SAFETY: we own it.
        unsafe { sys::whisper_vad_free(self.ptr) }
    }
}

/// Routes whisper/ggml logging. `None` silences it.
pub fn set_log_sink(sink: Option<fn(level: u32, text: &str)>) {
    static SINK: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
    let ptr = sink.map_or(std::ptr::null_mut(), |f| f as *mut ());
    SINK.store(ptr, Ordering::Release);
    unsafe extern "C" fn cb(level: sys::ggml_log_level, text: *const c_char, _: *mut c_void) {
        let raw = SINK.load(Ordering::Acquire);
        if raw.is_null() || text.is_null() {
            return;
        }
        // SAFETY: `raw` was stored from a `fn(u32, &str)` function pointer, and whisper passes a
        // NUL-terminated string.
        let f: fn(u32, &str) = unsafe { std::mem::transmute(raw) };
        let s = unsafe { CStr::from_ptr(text) }.to_string_lossy();
        // Never allow a Rust panic to unwind across the C++ FFI boundary.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            f(level, s.trim_end());
        }));
    }
    // SAFETY: the callback is a plain fn with no captured state.
    unsafe { sys::whisper_log_set(Some(cb), std::ptr::null_mut()) }
}

/// The whisper.cpp version string.
pub fn version() -> String {
    // SAFETY: static string.
    unsafe { cstr(sys::whisper_version()) }
}

/// The ISO code for every language whisper knows, in id order.
pub fn languages() -> Vec<(String, String)> {
    // SAFETY: static strings indexed by valid ids.
    unsafe {
        (0..=sys::whisper_lang_max_id()).map(|id| (cstr(sys::whisper_lang_str(id)), cstr(sys::whisper_lang_str_full(id)))).collect()
    }
}

unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: caller guarantees a NUL-terminated string.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}
