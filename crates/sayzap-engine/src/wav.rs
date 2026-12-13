//! WAV loading for the developer CLI and `TranscribeFile` (tests and benchmarks).

use std::f64::consts::PI;
use std::path::Path;

/// Reads a WAV file as 16 kHz mono f32, downmixing on the fly and band-limited resampling if needed.
pub fn read_16k_mono(path: &Path) -> Result<Vec<f32>, String> {
    let file_bytes = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("couldn't open {}: {e}", path.display()))?;
    let spec = reader.spec();
    if spec.sample_rate == 0 {
        return Err(format!("invalid WAV sample rate (0) in {}", path.display()));
    }
    if spec.channels == 0 {
        return Err(format!("invalid WAV channel count (0) in {}", path.display()));
    }
    let channels = spec.channels as usize;
    let inv_channels = 1.0 / channels as f32;
    let bytes_per_sample = ((spec.bits_per_sample as usize).max(8)).div_ceil(8);
    let max_file_frames = if file_bytes > 0 { file_bytes / (channels * bytes_per_sample).max(1) } else { 0 };
    // Bound initial allocation against actual file size so a malformed 4 GB WAV header can't OOM.
    let header_frames = (reader.len() as usize) / channels;
    let initial_cap = if max_file_frames > 0 { header_frames.min(max_file_frames) } else { header_frames.min(16_000 * 60) };
    let mut mono = Vec::with_capacity(initial_cap);
    let sample_err = |e: hound::Error| format!("corrupt WAV sample in {}: {e}", path.display());

    match spec.sample_format {
        hound::SampleFormat::Float => {
            if channels == 1 {
                for s in reader.samples::<f32>() {
                    mono.push(s.map_err(sample_err)?);
                }
            } else {
                let mut iter = reader.samples::<f32>();
                while let Some(first) = iter.next() {
                    let mut sum = first.map_err(sample_err)?;
                    let mut count = 1usize;
                    for _ in 1..channels {
                        if let Some(s) = iter.next() {
                            sum += s.map_err(sample_err)?;
                            count += 1;
                        }
                    }
                    mono.push(if count == channels { sum * inv_channels } else { sum / count as f32 });
                }
            }
        }
        hound::SampleFormat::Int => {
            if spec.bits_per_sample == 0 || spec.bits_per_sample > 32 {
                return Err(format!("unsupported WAV bit depth ({}) in {}", spec.bits_per_sample, path.display()));
            }
            let inv_scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            if channels == 1 {
                for s in reader.samples::<i32>() {
                    mono.push(s.map_err(sample_err)? as f32 * inv_scale);
                }
            } else {
                let mut iter = reader.samples::<i32>();
                while let Some(first) = iter.next() {
                    let mut sum = first.map_err(sample_err)? as f32;
                    let mut count = 1usize;
                    for _ in 1..channels {
                        if let Some(s) = iter.next() {
                            sum += s.map_err(sample_err)? as f32;
                            count += 1;
                        }
                    }
                    mono.push((sum * inv_scale) * if count == channels { inv_channels } else { 1.0 / count as f32 });
                }
            }
        }
    }

    if spec.sample_rate == 16_000 {
        return Ok(mono);
    }
    Ok(resample_sinc(&mono, spec.sample_rate, 16_000))
}

/// Band-limited Blackman-windowed sinc resampler so downsampling (e.g. 48 kHz → 16 kHz) applies a
/// proper anti-aliasing low-pass filter instead of dropping samples and folding high-frequency
/// noise into Whisper's speech band.
pub fn resample_sinc(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || from == 0 || to == 0 || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n_out = (input.len() as f64 / ratio).floor() as usize;
    if n_out == 0 {
        return Vec::new();
    }
    // Scale the low-pass cutoff below destination Nyquist when downsampling (0.94 margin).
    let cutoff = if from > to { 0.94 * (to as f64 / from as f64) } else { 0.94 };
    let half_taps = ((16.0 / cutoff).ceil() as isize).clamp(16, 96);
    let inv_half = 1.0 / half_taps as f64;
    let last = (input.len() - 1) as isize;
    let mut out = Vec::with_capacity(n_out);

    for i in 0..n_out {
        let center = i as f64 * ratio;
        let base = center.floor() as isize;
        let mut acc = 0.0f64;
        let mut norm = 0.0f64;
        for k in (1 - half_taps)..=half_taps {
            let idx = (base + k).clamp(0, last) as usize;
            let d = center - (base + k) as f64;
            let u = d * inv_half;
            if u.abs() >= 1.0 {
                continue;
            }
            let x = PI * cutoff * d;
            let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
            // Blackman window over [-half_taps, +half_taps]
            let w_arg = PI * (u + 1.0);
            let win = 0.42 - 0.5 * w_arg.cos() + 0.08 * (2.0 * w_arg).cos();
            let coeff = sinc * win;
            acc += input[idx] as f64 * coeff;
            norm += coeff;
        }
        out.push(if norm.abs() > 1e-12 { (acc / norm) as f32 } else { 0.0 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_handles_identity_empty_and_downsampling() {
        assert_eq!(resample_sinc(&[0.25, -0.5], 16_000, 16_000), vec![0.25, -0.5]);
        assert!(resample_sinc(&[], 48_000, 16_000).is_empty());
        let ramp: Vec<f32> = (0..480).map(|i| i as f32 / 480.0).collect();
        let down = resample_sinc(&ramp, 48_000, 16_000);
        assert_eq!(down.len(), 160);
        assert!((down[80] - 0.5).abs() < 5e-3);
    }

    #[test]
    fn resample_attenuates_aliasing_tones_above_nyquist() {
        // 12 kHz tone at 48 kHz is above 16 kHz's 8 kHz Nyquist and aliases to 4 kHz under linear
        // interpolation; windowed-sinc low-pass filtering should attenuate it by >40 dB.
        let n = 4800;
        let tone: Vec<f32> = (0..n).map(|i| (2.0 * std::f32::consts::PI * 12_000.0 * i as f32 / 48_000.0).sin()).collect();
        let down = resample_sinc(&tone, 48_000, 16_000);
        // Inspect the steady-state middle (away from boundary clamping).
        let mid = &down[100..down.len() - 100];
        let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
        assert!(rms < 0.01, "expected >40 dB anti-aliasing attenuation, got rms={rms}");
    }
}
