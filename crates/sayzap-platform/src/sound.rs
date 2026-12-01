//! Tiny feedback sounds, synthesized (no audio assets to license or ship).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
    Error,
}

/// Plays a cue on the default output, without blocking the caller.
pub fn play(cue: Cue) {
    std::thread::spawn(move || {
        if let Err(e) = play_blocking(cue) {
            log::debug!("sound cue failed: {e}");
        }
    });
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
    let mut out = Vec::new();
    for &(hz, dur) in notes(cue) {
        let n = (dur * rate as f32) as usize;
        for i in 0..n {
            let t = i as f32 / rate as f32;
            // Soft attack and exponential decay: a friendly "blip", not a beep.
            let env = (t / 0.004).min(1.0) * (-t * 28.0).exp();
            let s = (2.0 * std::f32::consts::PI * hz * t).sin() * 0.7 + (4.0 * std::f32::consts::PI * hz * t).sin() * 0.12;
            out.push(s * env * 0.18);
        }
    }
    out
}

fn play_blocking(cue: Cue) -> Result<(), String> {
    let host = cpal::default_host();
    let dev = host.default_output_device().ok_or("no output device")?;
    let supported = dev.default_output_config().map_err(|e| e.to_string())?;
    let rate = supported.sample_rate();
    let channels = supported.channels() as usize;
    let samples = render(cue, rate);
    let total = samples.len();
    let mut idx = 0usize;
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let config = supported.config();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream::<f32, _, _>(
            config,
            move |data: &mut [f32], _| {
                for frame in data.chunks_mut(channels) {
                    let s = samples.get(idx).copied().unwrap_or(0.0);
                    idx += 1;
                    for x in frame.iter_mut() {
                        *x = s;
                    }
                }
                if idx >= total {
                    let _ = done_tx.send(());
                }
            },
            |e| log::debug!("cue stream error: {e}"),
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_output_stream::<i16, _, _>(
            config,
            move |data: &mut [i16], _| {
                for frame in data.chunks_mut(channels) {
                    let s = samples.get(idx).copied().unwrap_or(0.0);
                    idx += 1;
                    for x in frame.iter_mut() {
                        *x = (s * 32767.0) as i16;
                    }
                }
                if idx >= total {
                    let _ = done_tx.send(());
                }
            },
            |e| log::debug!("cue stream error: {e}"),
            None,
        ),
        other => return Err(format!("unsupported output format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    let _ = done_rx.recv_timeout(std::time::Duration::from_millis(600));
    std::thread::sleep(std::time::Duration::from_millis(40));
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
