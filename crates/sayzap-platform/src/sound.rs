//! Tiny feedback sounds, synthesized (no audio assets to license or ship).
//!
//! Uses a single lazily-spawned worker thread that caches rendered PCM per `(Cue, rate)` and
//! signals playback completion via lock-free atomics (zero allocations or channel sends on the
//! real-time audio output callback).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use cpal::Sample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Sender, bounded};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
    Error,
}

impl Cue {
    fn index(self) -> usize {
        match self {
            Cue::Start => 0,
            Cue::Stop => 1,
            Cue::Error => 2,
        }
    }
}

/// Plays a cue on the default output, without blocking the caller.
pub fn play(cue: Cue) {
    static WORKER: OnceLock<Sender<Cue>> = OnceLock::new();
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = bounded::<Cue>(8);
        let _ = std::thread::Builder::new().name("sound-cue".into()).spawn(move || {
            let mut cached_rate = 0u32;
            let mut cache: [Option<Arc<[f32]>>; 3] = [None, None, None];
            while let Ok(mut cue) = rx.recv() {
                // Coalesce any queued cues so rapid triggers play only the latest.
                while let Ok(newer) = rx.try_recv() {
                    cue = newer;
                }
                if let Err(e) = play_blocking(cue, &mut cached_rate, &mut cache) {
                    log::debug!("sound cue failed: {e}");
                }
            }
        });
        tx
    });
    let _ = tx.try_send(cue);
}

fn notes(cue: Cue) -> &'static [(f32, f32)] {
    // (frequency Hz, duration s)
    match cue {
        Cue::Start => &[(784.0, 0.045), (1175.0, 0.07)],
        Cue::Stop => &[(1047.0, 0.045), (659.0, 0.07)],
        Cue::Error => &[(220.0, 0.09), (196.0, 0.12)],
    }
}

/// Renders a cue to mono samples at `rate` (also used by tests).
pub fn render(cue: Cue, rate: u32) -> Vec<f32> {
    let total: usize = notes(cue).iter().map(|&(_, dur)| (dur * rate as f32) as usize).sum();
    let mut out = Vec::with_capacity(total);
    let inv_rate = 1.0 / rate.max(1) as f32;
    for &(hz, dur) in notes(cue) {
        let n = (dur * rate as f32) as usize;
        let w = 2.0 * std::f32::consts::PI * hz;
        for i in 0..n {
            let t = i as f32 * inv_rate;
            // Soft attack and exponential decay: a friendly "blip", not a beep.
            let env = (t * 250.0).min(1.0) * (-t * 28.0).exp();
            let ph = w * t;
            let s = ph.sin() * 0.7 + (2.0 * ph).sin() * 0.12;
            out.push(s * env * 0.18);
        }
    }
    out
}

fn play_blocking(cue: Cue, cached_rate: &mut u32, cache: &mut [Option<Arc<[f32]>>; 3]) -> Result<(), String> {
    let host = cpal::default_host();
    let dev = host.default_output_device().ok_or("no output device")?;
    let supported = dev.default_output_config().map_err(|e| e.to_string())?;
    let rate = supported.sample_rate();
    let channels = supported.channels().max(1) as usize;
    if *cached_rate != rate {
        *cache = [None, None, None];
        *cached_rate = rate;
    }
    let samples = cache[cue.index()]
        .get_or_insert_with(|| Arc::from(render(cue, rate)))
        .clone();
    let total = samples.len();
    let idx = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let failed = Arc::new(AtomicBool::new(false));
    let config = supported.config();

    macro_rules! build_out {
        ($t:ty, $conv:expr) => {{
            let samples = Arc::clone(&samples);
            let idx = Arc::clone(&idx);
            let done = Arc::clone(&done);
            let failed = Arc::clone(&failed);
            dev.build_output_stream::<$t, _, _>(
                config,
                move |data: &mut [$t], _| {
                    let mut pos = idx.load(Ordering::Relaxed);
                    for frame in data.chunks_mut(channels) {
                        let s = if pos < total { samples[pos] } else { 0.0 };
                        pos = pos.saturating_add(1);
                        let v: $t = $conv(s);
                        for x in frame.iter_mut() {
                            *x = v;
                        }
                    }
                    idx.store(pos, Ordering::Relaxed);
                    if pos >= total {
                        done.store(true, Ordering::Release);
                    }
                },
                move |_e| {
                    failed.store(true, Ordering::Release);
                },
                None,
            )
        }};
    }

    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build_out!(f32, |s: f32| s),
        cpal::SampleFormat::I16 => build_out!(i16, |s: f32| s.to_sample::<i16>()),
        cpal::SampleFormat::I24 => build_out!(cpal::I24, |s: f32| s.to_sample::<cpal::I24>()),
        cpal::SampleFormat::I32 => build_out!(i32, |s: f32| s.to_sample::<i32>()),
        cpal::SampleFormat::I64 => build_out!(i64, |s: f32| s.to_sample::<i64>()),
        cpal::SampleFormat::I8 => build_out!(i8, |s: f32| s.to_sample::<i8>()),
        cpal::SampleFormat::U8 => build_out!(u8, |s: f32| s.to_sample::<u8>()),
        cpal::SampleFormat::U16 => build_out!(u16, |s: f32| s.to_sample::<u16>()),
        cpal::SampleFormat::U32 => build_out!(u32, |s: f32| s.to_sample::<u32>()),
        cpal::SampleFormat::F64 => build_out!(f64, |s: f32| s as f64),
        other => return Err(format!("unsupported output format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_millis(600);
    while !done.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    if done.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(35));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_short_and_quiet() {
        for cue in [Cue::Start, Cue::Stop, Cue::Error] {
            let s = render(cue, 48_000);
            assert!(s.len() < 48_000 / 4, "{cue:?} is under 250 ms");
            assert!(s.iter().all(|x| x.abs() <= 0.2));
        }
    }
}
