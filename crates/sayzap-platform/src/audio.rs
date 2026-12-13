//! Microphone capture: cpal on a dedicated thread, downmixed in a lock-free SPSC ring buffer
//! (zero heap allocations or syscalls on the real-time audio callback) and resampled via a
//! precomputed polyphase windowed-sinc FIR filter to 16 kHz mono f32.

use std::cell::UnsafeCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::Sample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const RATE: u32 = 16_000;
/// 20 ms at 16 kHz.
pub const CHUNK: usize = 320;
/// Power-of-two ring buffer capacity (~1.36 s at 48 kHz mono — plenty of headroom for bursts).
const RING_CAP: usize = 65_536;
const RING_MASK: usize = RING_CAP - 1;

/// Aligns producer and consumer atomics onto separate 128-byte cache lines (covering both x86
/// 64-byte and Apple Silicon 128-byte coherence granules) to prevent false sharing.
#[repr(align(128))]
struct CachePadded<T>(T);

/// Wait-free single-producer / single-consumer `f32` ring buffer.
/// The audio callback is the sole producer; the `mic` worker thread is the sole consumer.
struct SpscRing {
    buf: Box<[UnsafeCell<f32>]>,
    head: CachePadded<AtomicUsize>, // read index (written by consumer)
    tail: CachePadded<AtomicUsize>, // write index (written by producer)
    dropped: AtomicU64,
}

// SAFETY: `head` and `tail` partition the ring into disjoint producer/consumer index ranges,
// synchronized with Acquire/Release orderings.
unsafe impl Send for SpscRing {}
unsafe impl Sync for SpscRing {}

impl SpscRing {
    fn new() -> Self {
        let buf: Vec<UnsafeCell<f32>> = (0..RING_CAP).map(|_| UnsafeCell::new(0.0)).collect();
        Self {
            buf: buf.into_boxed_slice(),
            head: CachePadded(AtomicUsize::new(0)),
            tail: CachePadded(AtomicUsize::new(0)),
            dropped: AtomicU64::new(0),
        }
    }

    /// Pushes interleaved samples downmixed to mono directly into the ring with zero allocations.
    #[inline]
    fn push_downmixed<T: Copy>(&self, data: &[T], channels: usize, conv: impl Fn(T) -> f32) {
        let mut tail = self.tail.0.load(Ordering::Relaxed);
        let head = self.head.0.load(Ordering::Acquire);
        let free = RING_CAP.saturating_sub(tail.wrapping_sub(head));
        let frames = data.len() / channels;
        let to_write = frames.min(free);
        if frames > to_write {
            self.dropped.fetch_add((frames - to_write) as u64, Ordering::Relaxed);
        }
        if to_write == 0 {
            return;
        }
        if channels == 1 {
            for &s in &data[..to_write] {
                // SAFETY: sole producer owns `tail & RING_MASK` within `free` slots.
                unsafe { *self.buf[tail & RING_MASK].get() = conv(s) };
                tail = tail.wrapping_add(1);
            }
        } else {
            let inv = 1.0 / channels as f32;
            for frame in data[..to_write * channels].chunks_exact(channels) {
                let mut sum = 0.0f32;
                for &s in frame {
                    sum += conv(s);
                }
                // SAFETY: sole producer owns `tail & RING_MASK` within `free` slots.
                unsafe { *self.buf[tail & RING_MASK].get() = sum * inv };
                tail = tail.wrapping_add(1);
            }
        }
        self.tail.0.store(tail, Ordering::Release);
    }

    /// Drains all currently available samples into `dst`, returning how many were read.
    fn pop_into(&self, dst: &mut Vec<f32>) -> usize {
        let mut head = self.head.0.load(Ordering::Relaxed);
        let tail = self.tail.0.load(Ordering::Acquire);
        let avail = tail.wrapping_sub(head);
        if avail == 0 {
            return 0;
        }
        dst.reserve(avail);
        for _ in 0..avail {
            // SAFETY: sole consumer owns `head & RING_MASK` for `avail` slots after Acquire on `tail`.
            let v = unsafe { *self.buf[head & RING_MASK].get() };
            dst.push(v);
            head = head.wrapping_add(1);
        }
        self.head.0.store(head, Ordering::Release);
        avail
    }
}

/// A running capture. Dropping it stops the microphone.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub device_name: String,
    pub input_rate: u32,
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Input device names (the system default first), deduplicated preserving discovery order.
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.description().ok()).map(|d| d.name().to_string());
    let mut seen = HashSet::new();
    let mut names: Vec<String> = Vec::new();
    if let Some(def) = default {
        seen.insert(def.clone());
        names.push(def);
    }
    if let Ok(devices) = host.input_devices() {
        for d in devices {
            if let Ok(desc) = d.description() {
                let name = desc.name().to_string();
                if seen.insert(name.clone()) {
                    names.push(name);
                }
            }
        }
    }
    names
}

fn find_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(name) = name {
        if let Ok(mut devices) = host.input_devices()
            && let Some(d) = devices.find(|d| d.description().map(|desc| desc.name() == name).unwrap_or(false))
        {
            return Some(d);
        }
        log::warn!("microphone {name:?} not found; using the default");
    }
    host.default_input_device()
}

impl Capture {
    /// Opens the microphone. `on_audio(samples, level)` gets 16 kHz mono chunks and a 0–1 level
    /// on a capture worker thread.
    pub fn start(device: Option<&str>, on_audio: impl FnMut(&[f32], f32) + Send + 'static) -> Result<Capture, String> {
        Self::start_with_error(device, on_audio, |_| {})
    }

    /// Opens the microphone and reports mid-session device/stream disconnects via `on_error`
    /// instead of silently recording dead air.
    pub fn start_with_error(
        device: Option<&str>,
        mut on_audio: impl FnMut(&[f32], f32) + Send + 'static,
        mut on_error: impl FnMut(String) + Send + 'static,
    ) -> Result<Capture, String> {
        let device_name = device.map(String::from);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(String, u32), String>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("mic".into())
            .spawn(move || {
                let Some(dev) = find_device(device_name.as_deref()) else {
                    let _ = ready_tx.send(Err("No microphone found. Plug one in or pick one in Settings › Audio.".into()));
                    return;
                };
                let name = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Microphone".into());
                let supported = match dev.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("The microphone can't be opened ({e}).")));
                        return;
                    }
                };
                let channels = supported.channels().max(1) as usize;
                let rate = supported.sample_rate();
                let format = supported.sample_format();
                let config = supported.config();
                let ring = Arc::new(SpscRing::new());
                let stream_error = Arc::new(AtomicBool::new(false));
                let err_msg = Arc::new(std::sync::Mutex::new(None::<String>));
                let err_flag = Arc::clone(&stream_error);
                let err_slot = Arc::clone(&err_msg);
                let err_fn = move |e: cpal::Error| {
                    if let Ok(mut g) = err_slot.try_lock()
                        && g.is_none()
                    {
                        *g = Some(e.to_string());
                    }
                    err_flag.store(true, Ordering::Release);
                };
                macro_rules! build {
                    ($t:ty, $conv:expr) => {{
                        let r = Arc::clone(&ring);
                        dev.build_input_stream::<$t, _, _>(
                            config.clone(),
                            move |data: &[$t], _| {
                                r.push_downmixed(data, channels, $conv);
                            },
                            err_fn,
                            None,
                        )
                    }};
                }
                let stream = match format {
                    cpal::SampleFormat::F32 => build!(f32, |s: f32| s),
                    cpal::SampleFormat::I16 => build!(i16, |s: i16| s.to_sample::<f32>()),
                    cpal::SampleFormat::I24 => build!(cpal::I24, |s: cpal::I24| s.to_sample::<f32>()),
                    cpal::SampleFormat::I32 => build!(i32, |s: i32| s.to_sample::<f32>()),
                    cpal::SampleFormat::I64 => build!(i64, |s: i64| s.to_sample::<f32>()),
                    cpal::SampleFormat::I8 => build!(i8, |s: i8| s.to_sample::<f32>()),
                    cpal::SampleFormat::U8 => build!(u8, |s: u8| s.to_sample::<f32>()),
                    cpal::SampleFormat::U16 => build!(u16, |s: u16| s.to_sample::<f32>()),
                    cpal::SampleFormat::U32 => build!(u32, |s: u32| s.to_sample::<f32>()),
                    cpal::SampleFormat::F64 => build!(f64, |s: f64| s as f32),
                    other => {
                        let _ = ready_tx.send(Err(format!("Unsupported microphone format {other:?}.")));
                        return;
                    }
                };
                let stream = match stream {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(permission_hint(&e.to_string())));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(permission_hint(&e.to_string())));
                    return;
                }
                // If `Capture::start` already timed out and dropped `ready_rx` or set `stop`, exit
                // immediately so we never leak an open microphone stream.
                if stop_thread.load(Ordering::Acquire) || ready_tx.send(Ok((name, rate))).is_err() {
                    drop(stream);
                    return;
                }
                let mut resampler = Resampler::new(rate, RATE);
                let mut raw = Vec::with_capacity(4096);
                let mut out = Vec::with_capacity(CHUNK * 4);
                let mut pending: Vec<f32> = Vec::with_capacity(CHUNK * 4);
                let mut logged_drops = 0u64;
                let mut drain_pending = |raw: &mut Vec<f32>, out: &mut Vec<f32>, pending: &mut Vec<f32>, on_audio: &mut dyn FnMut(&[f32], f32)| {
                    raw.clear();
                    if ring.pop_into(raw) == 0 {
                        return false;
                    }
                    out.clear();
                    resampler.process(raw, out);
                    pending.extend_from_slice(out);
                    let mut offset = 0usize;
                    while pending.len() - offset >= CHUNK {
                        let chunk = &pending[offset..offset + CHUNK];
                        on_audio(chunk, level_of(chunk));
                        offset += CHUNK;
                    }
                    if offset > 0 {
                        pending.drain(..offset);
                    }
                    true
                };
                while !stop_thread.load(Ordering::Acquire) {
                    if stream_error.swap(false, Ordering::Acquire) {
                        let detail = err_msg.lock().ok().and_then(|mut g| g.take()).unwrap_or_else(|| "device disconnected".into());
                        log::warn!("microphone stream stopped: {detail}");
                        on_error(format!("The microphone disconnected ({detail})."));
                        break;
                    }
                    let drops = ring.dropped.load(Ordering::Relaxed);
                    if drops > logged_drops {
                        log::debug!("microphone ring dropped {} frames", drops - logged_drops);
                        logged_drops = drops;
                    }
                    if !drain_pending(&mut raw, &mut out, &mut pending, &mut on_audio) {
                        std::thread::sleep(Duration::from_millis(4));
                    }
                }
                // Stop hardware capture first, then flush any remaining buffered frames so trailing
                // syllables are never lost.
                drop(stream);
                drain_pending(&mut raw, &mut out, &mut pending, &mut on_audio);
                if !pending.is_empty() {
                    let level = level_of(&pending);
                    on_audio(&pending, level);
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok((device_name, input_rate))) => Ok(Capture { stop, thread: Some(thread), device_name, input_rate }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                // Signal the thread to exit immediately if device init eventually unblocks.
                stop.store(true, Ordering::Release);
                Err("The microphone didn't start in time.".into())
            }
        }
    }
}

fn permission_hint(err: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("Couldn't open the microphone ({err}). Allow Sayzap in System Settings › Privacy & Security › Microphone.")
    } else if cfg!(windows) {
        format!("Couldn't open the microphone ({err}). Check Settings › Privacy & security › Microphone.")
    } else {
        format!("Couldn't open the microphone ({err}).")
    }
}

/// RMS of a chunk mapped from −60…0 dBFS to 0…1 (4-way unrolled for SIMD FMA auto-vectorization).
pub fn level_of(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let (mut s0, mut s1, mut s2, mut s3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (chunks, rem) = samples.as_chunks::<4>();
    for c in chunks {
        s0 += c[0] * c[0];
        s1 += c[1] * c[1];
        s2 += c[2] * c[2];
        s3 += c[3] * c[3];
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    for &x in rem {
        sum += x * x;
    }
    let mean_sq = sum / samples.len() as f32;
    let db = 10.0 * mean_sq.max(1e-12).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

enum PolyphaseMode {
    Passthrough,
    /// Exact rational phase bank: `up` phases (each `taps` pre-normalized `f32` weights, multiple of
    /// 8), advancing by precomputed `step_int` + `step_rem / up` with zero integer divisions.
    Exact {
        up: usize,
        step_int: usize,
        step_rem: usize,
        taps: usize,
        phase: usize,
        int_pos: usize,
        table: Vec<f32>,
    },
    /// Fallback for exotic non-rational/high-numerator ratios: 256 precomputed phases with linear
    /// interpolation between adjacent phases.
    Interp {
        step: f64,
        pos: f64,
        taps: usize,
        n_phases: usize,
        table: Vec<f32>,
    },
}

/// Streaming polyphase windowed-sinc resampler (Blackman window, ≥48 taps scaled for high
/// decimation ratios like 96 kHz → 16 kHz). Precomputes normalized FIR phases once at construction
/// so runtime processing is a branchless contiguous `f32` dot product with zero trig calls.
pub struct Resampler {
    buf: Vec<f32>,
    mode: PolyphaseMode,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

fn build_phase(frac: f64, cutoff: f64, half_taps: usize, dst: &mut Vec<f32>) {
    let taps = half_taps * 2;
    let mut weights = Vec::with_capacity(taps);
    let mut sum = 0.0f64;
    for i in 0..taps {
        // Matches k in (-half_taps + 1)..=half_taps.
        let k = i as isize - (half_taps as isize - 1);
        let x = k as f64 - frac;
        let w = sinc(x * cutoff) * blackman(x / half_taps as f64);
        weights.push(w);
        sum += w;
    }
    let inv = if sum.abs() > 1e-9 { 1.0 / sum } else { 0.0 };
    for w in weights {
        dst.push((w * inv) as f32);
    }
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        if from == 0 || to == 0 || from == to {
            return Self { buf: Vec::new(), mode: PolyphaseMode::Passthrough };
        }
        let ratio = from as f64 / to as f64;
        // Scale tap count with decimation ratio above 3× and round `half_taps` up to a multiple of
        // 4 so `taps = half_taps * 2` is always a multiple of 8 for clean SIMD unrolling.
        let raw_half = (24.0 * (ratio / 3.0).max(1.0)).ceil().clamp(24.0, 96.0) as usize;
        let half_taps = ((raw_half + 3) & !3).min(96);
        let taps = half_taps * 2;
        let cutoff = (to as f64 / from as f64).min(1.0) * 0.92;
        let g = gcd(from, to);
        let up = (to / g) as usize;
        let down = (from / g) as usize;

        // Pre-seed leading zeros corresponding to `k = -half_taps + 1 .. 0` so the tap window is
        // always in-bounds and the inner dot product is completely branchless.
        let mut buf = Vec::with_capacity(8192);
        buf.resize(half_taps - 1, 0.0);

        let mode = if up <= 512 {
            let mut table = Vec::with_capacity(up * taps);
            for p in 0..up {
                let frac = p as f64 / up as f64;
                build_phase(frac, cutoff, half_taps, &mut table);
            }
            PolyphaseMode::Exact { up, step_int: down / up, step_rem: down % up, taps, phase: 0, int_pos: 0, table }
        } else {
            const N_PHASES: usize = 256;
            let mut table = Vec::with_capacity((N_PHASES + 1) * taps);
            for p in 0..=N_PHASES {
                let frac = p as f64 / N_PHASES as f64;
                build_phase(frac, cutoff, half_taps, &mut table);
            }
            PolyphaseMode::Interp { step: ratio, pos: 0.0, taps, n_phases: N_PHASES, table }
        };
        Self { buf, mode }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        match &mut self.mode {
            PolyphaseMode::Passthrough => {
                out.extend_from_slice(input);
            }
            PolyphaseMode::Exact { up, step_int, step_rem, taps, phase, int_pos, table } => {
                self.buf.extend_from_slice(input);
                let buf_len = self.buf.len();
                let mut pos = *int_pos;
                let mut ph = *phase;
                let up_val = *up;
                let s_int = *step_int;
                let s_rem = *step_rem;
                let t = *taps;
                while pos + t <= buf_len {
                    let window = &self.buf[pos..pos + t];
                    let coeffs = &table[ph * t..(ph + 1) * t];
                    // 8 independent accumulators let LLVM emit 2×4-wide NEON/SSE FMA lanes.
                    let (mut a0, mut a1, mut a2, mut a3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    let (mut a4, mut a5, mut a6, mut a7) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for (w, c) in window.as_chunks::<8>().0.iter().zip(coeffs.as_chunks::<8>().0) {
                        a0 += w[0] * c[0];
                        a1 += w[1] * c[1];
                        a2 += w[2] * c[2];
                        a3 += w[3] * c[3];
                        a4 += w[4] * c[4];
                        a5 += w[5] * c[5];
                        a6 += w[6] * c[6];
                        a7 += w[7] * c[7];
                    }
                    out.push(((a0 + a1) + (a2 + a3)) + ((a4 + a5) + (a6 + a7)));
                    pos += s_int;
                    ph += s_rem;
                    if ph >= up_val {
                        ph -= up_val;
                        pos += 1;
                    }
                }
                if pos > 0 {
                    let drop = pos.min(self.buf.len());
                    self.buf.drain(..drop);
                    pos -= drop;
                }
                *int_pos = pos;
                *phase = ph;
            }
            PolyphaseMode::Interp { step, pos, taps, n_phases, table } => {
                self.buf.extend_from_slice(input);
                let buf_len = self.buf.len();
                let n_ph = *n_phases;
                let t = *taps;
                while (*pos as usize) + t <= buf_len {
                    let center = *pos as usize;
                    let frac = *pos - center as f64;
                    let scaled = frac * n_ph as f64;
                    let p0 = (scaled as usize).min(n_ph - 1);
                    let alpha = (scaled - p0 as f64) as f32;
                    let window = &self.buf[center..center + t];
                    let c0 = &table[p0 * t..(p0 + 1) * t];
                    let c1 = &table[(p0 + 1) * t..(p0 + 2) * t];
                    let (mut x0, mut x1, mut x2, mut x3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    let (mut y0, mut y1, mut y2, mut y3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for ((w, k0), k1) in window.as_chunks::<4>().0.iter().zip(c0.as_chunks::<4>().0).zip(c1.as_chunks::<4>().0) {
                        x0 += w[0] * k0[0];
                        x1 += w[1] * k0[1];
                        x2 += w[2] * k0[2];
                        x3 += w[3] * k0[3];
                        y0 += w[0] * k1[0];
                        y1 += w[1] * k1[1];
                        y2 += w[2] * k1[2];
                        y3 += w[3] * k1[3];
                    }
                    let a0 = (x0 + x1) + (x2 + x3);
                    let a1 = (y0 + y1) + (y2 + y3);
                    out.push(a0 + (a1 - a0) * alpha);
                    *pos += *step;
                }
                let drop = (*pos as usize).min(self.buf.len());
                if drop > 0 {
                    self.buf.drain(..drop);
                    *pos -= drop as f64;
                }
            }
        }
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) }
}

fn blackman(t: f64) -> f64 {
    // t in [-1, 1]
    if t.abs() >= 1.0 {
        return 0.0;
    }
    let c = (std::f64::consts::PI * (t + 1.0)).cos();
    // cos(2a) = 2*cos(a)^2 - 1
    0.42 - 0.5 * c + 0.08 * (2.0 * c * c - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin() * 0.5).collect()
    }

    fn amplitude_at(samples: &[f32], rate: u32, hz: f32) -> f32 {
        // Single-bin DFT
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in samples.iter().enumerate() {
            let ph = 2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32;
            re += s * ph.cos();
            im += s * ph.sin();
        }
        2.0 * (re * re + im * im).sqrt() / samples.len() as f32
    }

    #[test]
    fn resamples_48k_and_44k_keeping_speech_and_dropping_aliases() {
        for from in [48_000u32, 44_100, 96_000, 22_050] {
            let mut r = Resampler::new(from, RATE);
            let mut out = Vec::new();
            // Feed in odd-sized blocks like a real device.
            let input: Vec<f32> = tone(from, 440.0, 1.0).iter().zip(tone(from, 10_000.0, 1.0)).map(|(a, b)| a + b).collect();
            for block in input.chunks(437) {
                r.process(block, &mut out);
            }
            let expected = (RATE as f32 * 1.0) as usize;
            assert!((out.len() as i64 - expected as i64).abs() < 64, "{from}: {} samples", out.len());
            let body = &out[2000..out.len() - 2000];
            let speech = amplitude_at(body, RATE, 440.0);
            assert!((speech - 0.5).abs() < 0.03, "{from}: 440 Hz amplitude {speech}");
            // 10 kHz is above 8 kHz Nyquist: it must not alias down to 6 kHz.
            let alias = amplitude_at(body, RATE, 6_000.0);
            assert!(alias < 0.01, "{from}: alias {alias}");
        }
    }

    #[test]
    fn spsc_ring_round_trips_and_downmixes() {
        let ring = SpscRing::new();
        ring.push_downmixed(&[0.2f32, 0.6, -0.4, 0.4], 2, |x| x);
        let mut out = Vec::new();
        assert_eq!(ring.pop_into(&mut out), 2);
        assert!((out[0] - 0.4).abs() < 1e-6);
        assert!((out[1] - 0.0).abs() < 1e-6);
        ring.push_downmixed(&[0.75f32], 1, |x| x);
        out.clear();
        assert_eq!(ring.pop_into(&mut out), 1);
        assert_eq!(out[0], 0.75);
    }

    #[test]
    fn passthrough_and_levels() {
        let mut r = Resampler::new(16_000, 16_000);
        let mut out = Vec::new();
        r.process(&[0.1, 0.2], &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
        assert_eq!(level_of(&[0.0; 320]), 0.0);
        assert!(level_of(&tone(16_000, 300.0, 0.02)) > 0.8);
    }
}
