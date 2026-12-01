//! Microphone capture: cpal on a dedicated thread, downmixed and resampled to 16 kHz mono f32
//! (what whisper wants), handed out in ~20 ms chunks with a level for the waveform.

use std::sync::mpsc;
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const RATE: u32 = 16_000;
/// 20 ms at 16 kHz.
pub const CHUNK: usize = 320;

/// A running capture. Dropping it stops the microphone.
pub struct Capture {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    pub device_name: String,
    pub input_rate: u32,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Input device names (the system default first).
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.description().ok()).map(|d| d.name().to_string());
    let mut names: Vec<String> = host
        .input_devices()
        .map(|it| it.filter_map(|d| d.description().ok().map(|d| d.name().to_string())).collect())
        .unwrap_or_default();
    names.dedup();
    if let Some(def) = default {
        names.retain(|n| *n != def);
        names.insert(0, def);
    }
    names
}

fn find_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(name) = name {
        if let Ok(mut devices) = host.input_devices() {
            if let Some(d) = devices.find(|d| d.description().map(|desc| desc.name() == name).unwrap_or(false)) {
                return Some(d);
            }
        }
        log::warn!("microphone {name:?} not found; using the default");
    }
    host.default_input_device()
}

impl Capture {
    /// Opens the microphone. `on_audio(samples, level)` gets 16 kHz mono chunks and a 0–1 level
    /// on a capture worker thread.
    pub fn start(device: Option<&str>, mut on_audio: impl FnMut(&[f32], f32) + Send + 'static) -> Result<Capture, String> {
        let device_name = device.map(String::from);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(String, u32), String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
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
                let (pcm_tx, pcm_rx) = crossbeam_channel::bounded::<Vec<f32>>(256);
                let err_fn = |e| log::warn!("microphone stream error: {e}");
                macro_rules! build {
                    ($t:ty, $conv:expr) => {{
                        let tx = pcm_tx.clone();
                        dev.build_input_stream::<$t, _, _>(
                            config.clone(),
                            move |data: &[$t], _| {
                                let mono: Vec<f32> = data.chunks(channels).map(|f| f.iter().map(|&s| $conv(s)).sum::<f32>() / channels as f32).collect();
                                let _ = tx.try_send(mono);
                            },
                            err_fn,
                            None,
                        )
                    }};
                }
                let stream = match format {
                    cpal::SampleFormat::F32 => build!(f32, |s: f32| s),
                    cpal::SampleFormat::I16 => build!(i16, |s: i16| s as f32 / 32768.0),
                    cpal::SampleFormat::U16 => build!(u16, |s: u16| (s as f32 - 32768.0) / 32768.0),
                    cpal::SampleFormat::I32 => build!(i32, |s: i32| s as f32 / 2_147_483_648.0),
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
                let _ = ready_tx.send(Ok((name, rate)));
                drop(pcm_tx);
                let mut resampler = Resampler::new(rate, RATE);
                let mut out = Vec::with_capacity(CHUNK * 4);
                let mut pending: Vec<f32> = Vec::with_capacity(CHUNK * 4);
                loop {
                    if stop_rx.try_recv().is_ok() {
                        break;
                    }
                    match pcm_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                        Ok(block) => {
                            out.clear();
                            resampler.process(&block, &mut out);
                            pending.extend_from_slice(&out);
                            while pending.len() >= CHUNK {
                                let chunk: Vec<f32> = pending.drain(..CHUNK).collect();
                                let level = level_of(&chunk);
                                on_audio(&chunk, level);
                            }
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
                if !pending.is_empty() {
                    let level = level_of(&pending);
                    on_audio(&pending, level);
                }
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(std::time::Duration::from_secs(8)) {
            Ok(Ok((device_name, input_rate))) => Ok(Capture { stop: Some(stop_tx), thread: Some(thread), device_name, input_rate }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("The microphone didn't start in time.".into()),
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

/// RMS of a chunk mapped from −60…0 dBFS to 0…1.
pub fn level_of(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Streaming windowed-sinc resampler (Blackman window, ±24 taps), good enough for speech and
/// dependency-free. DC gain is normalized per output sample.
pub struct Resampler {
    step: f64,
    cutoff: f64,
    half: isize,
    buf: Vec<f32>,
    pos: f64,
    passthrough: bool,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let step = from as f64 / to as f64;
        Self {
            step,
            cutoff: (to as f64 / from as f64).min(1.0) * 0.92,
            half: 24,
            buf: Vec::with_capacity(8192),
            pos: 0.0,
            passthrough: from == to,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let half = self.half;
        while self.pos + (half as f64) + 1.0 < self.buf.len() as f64 {
            let center = self.pos.floor() as isize;
            let frac = self.pos - center as f64;
            let mut acc = 0.0f64;
            let mut norm = 0.0f64;
            for k in (-half + 1)..=half {
                let idx = center + k;
                if idx < 0 {
                    continue;
                }
                let x = k as f64 - frac;
                let w = sinc(x * self.cutoff) * blackman(x / half as f64);
                acc += self.buf[idx as usize] as f64 * w;
                norm += w;
            }
            out.push(if norm.abs() > 1e-9 { (acc / norm) as f32 } else { 0.0 });
            self.pos += self.step;
        }
        let drop = (self.pos.floor() as isize - half).max(0) as usize;
        if drop > 0 {
            self.buf.drain(..drop.min(self.buf.len()));
            self.pos -= drop as f64;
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
    let a = std::f64::consts::PI * (t + 1.0);
    0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos()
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
        for from in [48_000u32, 44_100] {
            let mut r = Resampler::new(from, RATE);
            let mut out = Vec::new();
            // Feed in odd-sized blocks like a real device.
            let input: Vec<f32> = tone(from, 440.0, 1.0).iter().zip(tone(from, 12_000.0, 1.0)).map(|(a, b)| a + b).collect();
            for block in input.chunks(437) {
                r.process(block, &mut out);
            }
            let expected = (RATE as f32 * 1.0) as usize;
            assert!((out.len() as i64 - expected as i64).abs() < 64, "{from}: {} samples", out.len());
            let body = &out[2000..out.len() - 2000];
            let speech = amplitude_at(body, RATE, 440.0);
            assert!((speech - 0.5).abs() < 0.03, "{from}: 440 Hz amplitude {speech}");
            // 12 kHz is above 8 kHz Nyquist: it must not alias down to 4 kHz.
            let alias = amplitude_at(body, RATE, 4_000.0);
            assert!(alias < 0.01, "{from}: alias {alias}");
        }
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
