//! `sayzap-engine`: the speech and language-model sidecar.
//!
//! Default mode speaks the framed protocol in `sayzap-proto` over stdin/stdout. Stdout carries
//! only protocol frames; logs go to stderr (the app captures them into its log file).
//!
//! Developer modes:
//! ```text
//! sayzap-engine --devices
//! sayzap-engine --transcribe clip.wav --model ggml-base.bin [--vad silero.bin] [--lang en] [--best]
//! sayzap-engine --rewrite "um so hi" --llm model.gguf
//! sayzap-engine --bench --model ggml-base.bin [--seconds 8]
//! ```

mod llm;
mod stt;
mod wav;

use std::io::{self, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use crossbeam_channel::unbounded;
use sayzap_proto::{self as proto, Event, Frame, Request};
use sayzap_whisper_sys::AbortFlag;

/// Serialized writer for protocol events.
#[derive(Clone)]
pub struct Out(Arc<Mutex<BufWriter<io::Stdout>>>);

impl Out {
    pub fn send(&self, ev: &Event) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if proto::write_json(&mut *guard, ev).is_err() {
            // The app went away; nothing useful left to do.
            std::process::exit(0);
        }
    }

    pub fn log(&self, level: &str, message: impl Into<String>) {
        let message = message.into();
        let _ = writeln!(io::stderr(), "[engine {level}] {message}");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveDecode {
    None,
    Partial(u64),
    Final(u64),
}

struct AbortInner {
    active: ActiveDecode,
    shutting_down: bool,
}

/// Scoped abort coordinator for Whisper decodes:
/// - `SessionEnd { id }` only aborts an in-flight *partial* decode of that exact session (never
///   aborting a queued or in-flight final decode of an earlier session).
/// - `SessionCancel { id }` aborts either a partial or final decode of that exact session.
/// - Shutdown / stdin EOF aborts any active decode immediately so the process exits cleanly.
#[derive(Clone)]
pub struct AbortControl {
    flag: AbortFlag,
    inner: Arc<Mutex<AbortInner>>,
}

impl AbortControl {
    pub fn new() -> Self {
        Self {
            flag: AbortFlag::default(),
            inner: Arc::new(Mutex::new(AbortInner { active: ActiveDecode::None, shutting_down: false })),
        }
    }

    pub fn flag(&self) -> &AbortFlag {
        &self.flag
    }

    pub fn begin_partial(&self, id: u64) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.shutting_down {
            return false;
        }
        self.flag.clear();
        g.active = ActiveDecode::Partial(id);
        true
    }

    pub fn begin_final(&self, id: u64) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.shutting_down {
            return false;
        }
        self.flag.clear();
        g.active = ActiveDecode::Final(id);
        true
    }

    pub fn end_decode(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.active = ActiveDecode::None;
        if !g.shutting_down {
            self.flag.clear();
        }
    }

    pub fn abort_partial(&self, id: u64) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.active == ActiveDecode::Partial(id) {
            self.flag.set();
        }
    }

    pub fn abort_session(&self, id: u64) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.active == ActiveDecode::Partial(id) || g.active == ActiveDecode::Final(id) {
            self.flag.set();
        }
    }

    pub fn abort_shutdown(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.shutting_down = true;
        self.flag.set();
    }
}

impl Default for AbortControl {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
fn macos_perf_cores() -> Option<usize> {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn sysctlbyname(name: *const c_char, oldp: *mut c_void, oldlenp: *mut usize, newp: *mut c_void, newlen: usize) -> c_int;
    }
    let mut count: i32 = 0;
    let mut size = std::mem::size_of::<i32>();
    // SAFETY: valid NUL-terminated sysctl name and properly sized output buffer.
    let rc = unsafe {
        sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            (&raw mut count).cast::<c_void>(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc == 0 && count > 0 { Some(count as usize) } else { None }
}

pub fn threads() -> i32 {
    static THREADS: OnceLock<i32> = OnceLock::new();
    *THREADS.get_or_init(|| {
        #[cfg(target_os = "macos")]
        if let Some(pcores) = macos_perf_cores() {
            // Keep ggml barriers on Apple Silicon performance cores instead of stalling on E-cores.
            return pcores.clamp(1, 8) as i32;
        }
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        // Leave headroom for the UI and audio threads without oversubscribing 1-core VMs.
        n.saturating_sub(2).clamp(1, n.min(8)) as i32
    })
}

#[allow(dead_code)]
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|p| p.to_path_buf())
}

/// Loads runtime ggml backends (CPU variants, Vulkan) shipped next to the executable.
fn init_backends() -> llama_cpp_2::llama_backend::LlamaBackend {
    #[cfg(feature = "dynamic-backends")]
    {
        if let Some(dir) = exe_dir() {
            llama_cpp_2::llama_backend::load_backends_from_path(&dir);
        }
    }
    let mut backend = llama_cpp_2::llama_backend::LlamaBackend::init().expect("llama backend init");
    if std::env::var_os("SAYZAP_ENGINE_VERBOSE").is_none() {
        backend.void_logs();
        sayzap_whisper_sys::set_log_sink(Some(|level, text| {
            // ggml levels: 1 debug, 2 info, 3 warn, 4 error
            // "failed to decode/encode" is what an aborted partial looks like; we handle it.
            // Use `writeln!` instead of `eprintln!` so a closed stderr pipe never panics in FFI.
            if level >= 3 && !text.is_empty() && !text.contains("failed to decode") && !text.contains("failed to encode") {
                let _ = writeln!(io::stderr(), "[whisper] {text}");
            }
        }));
    }
    backend
}

fn devices() -> (Vec<proto::Device>, Option<String>) {
    use llama_cpp_2::LlamaBackendDeviceType as T;
    let mut gpu_backend = None;
    let devs = llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .map(|d| {
            let kind = match d.device_type {
                T::Cpu => "cpu",
                T::Gpu => "gpu",
                T::IntegratedGpu => "igpu",
                T::Accelerator => "accel",
                #[allow(unreachable_patterns)]
                _ => "other",
            };
            if matches!(kind, "gpu" | "igpu") && gpu_backend.is_none() {
                gpu_backend = Some(d.backend.clone());
            }
            proto::Device {
                name: d.name,
                description: d.description,
                kind: kind.into(),
                backend: d.backend,
                memory_total_mb: (d.memory_total / (1024 * 1024)) as u64,
                memory_free_mb: (d.memory_free / (1024 * 1024)) as u64,
            }
        })
        .collect();
    (devs, gpu_backend)
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let backend = Arc::new(init_backends());

    if args.iter().any(|a| a == "--devices") {
        let (devs, gpu) = devices();
        println!("whisper.cpp {} | gpu backend: {:?} | threads {}", sayzap_whisper_sys::version(), gpu, threads());
        for d in devs {
            println!("  {} [{}] {} — {} MB free / {} MB", d.name, d.kind, d.description, d.memory_free_mb, d.memory_total_mb);
        }
        return;
    }
    if let Some(path) = flag(&args, "--transcribe") {
        std::process::exit(stt::cli_transcribe(&args, &path));
    }
    if args.iter().any(|a| a == "--bench") {
        std::process::exit(stt::cli_bench(&args));
    }
    if let Some(text) = flag(&args, "--rewrite") {
        std::process::exit(llm::cli_rewrite(&backend, &args, &text));
    }

    serve(backend);
}

/// The stdio protocol loop.
fn serve(backend: Arc<llama_cpp_2::llama_backend::LlamaBackend>) {
    let out = Out(Arc::new(Mutex::new(BufWriter::with_capacity(8192, io::stdout()))));
    let (stt_tx, stt_rx) = unbounded::<stt::Msg>();
    let (llm_tx, llm_rx) = unbounded::<llm::Msg>();
    let abort = AbortControl::new();

    let stt_out = out.clone();
    let stt_abort = abort.clone();
    let stt_thread = std::thread::Builder::new()
        .name("stt".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || stt::worker(stt_rx, stt_out, stt_abort))
        .expect("spawn stt");
    let llm_out = out.clone();
    let llm_backend = Arc::clone(&backend);
    let llm_thread = std::thread::Builder::new()
        .name("llm".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || llm::worker(llm_rx, llm_out, llm_backend))
        .expect("spawn llm");

    let started = Instant::now();
    let mut stdin = BufReader::with_capacity(1 << 16, io::stdin().lock());
    loop {
        let frame = match proto::read_frame(&mut stdin) {
            Ok(Some(f)) => f,
            Ok(None) => break, // app closed our stdin: shut down
            Err(e) => {
                out.send(&Event::Error { id: None, message: format!("protocol error: {e}"), fatal: true });
                break;
            }
        };
        match frame {
            Frame::Audio { session, samples } => {
                let _ = stt_tx.send(stt::Msg::Audio { session, samples });
            }
            Frame::Json(bytes) => {
                let req: Request = match serde_json::from_slice(&bytes) {
                    Ok(r) => r,
                    Err(e) => {
                        out.send(&Event::Error { id: None, message: format!("bad request: {e}"), fatal: false });
                        continue;
                    }
                };
                match req {
                    Request::Hello { protocol } => {
                        if protocol != proto::PROTOCOL {
                            out.send(&Event::Error {
                                id: None,
                                message: format!("protocol mismatch: app {protocol}, engine {}", proto::PROTOCOL),
                                fatal: true,
                            });
                            break;
                        }
                        let (devices, gpu_backend) = devices();
                        out.send(&Event::Ready {
                            protocol: proto::PROTOCOL,
                            engine_version: env!("CARGO_PKG_VERSION").into(),
                            whisper_version: sayzap_whisper_sys::version(),
                            devices,
                            gpu_backend,
                            threads: threads() as u32,
                        });
                        out.log("info", format!("ready after {} ms", started.elapsed().as_millis()));
                    }
                    Request::SessionEnd { id } => {
                        // Only abort an in-flight *partial* decode for this exact session so an
                        // earlier session's final decode can never be aborted by a later session.
                        abort.abort_partial(id);
                        let _ = stt_tx.send(stt::Msg::End { id });
                    }
                    Request::SessionCancel { id } => {
                        abort.abort_session(id);
                        let _ = stt_tx.send(stt::Msg::Cancel { id });
                    }
                    Request::LoadLlm { .. } | Request::Rewrite { .. } => {
                        let _ = llm_tx.send(llm::Msg::Request(req));
                    }
                    Request::Unload { model: proto::ModelKind::Llm } => {
                        let _ = llm_tx.send(llm::Msg::Request(req));
                    }
                    Request::Shutdown => break,
                    other => {
                        let _ = stt_tx.send(stt::Msg::Request(other));
                    }
                }
            }
        }
    }
    abort.abort_shutdown();
    drop(stt_tx);
    drop(llm_tx);
    let _ = stt_thread.join();
    let _ = llm_thread.join();
    let _ = io::stdout().flush();
}
