//! WAV loading for the developer CLI and `TranscribeFile` (tests and benchmarks).

use std::path::Path;

/// Reads a WAV file as 16 kHz mono f32, downmixing on the fly and linearly resampling if needed.
pub fn read_16k_mono(path: &Path) -> Result<Vec<f32>, String> {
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
    let total_frames = (reader.len() as usize) / channels;
    let mut mono = Vec::with_capacity(total_frames);

    match spec.sample_format {
        hound::SampleFormat::Float => {
            if channels == 1 {
                for s in reader.samples::<f32>() {
                    mono.push(s.unwrap_or(0.0));
                }
            } else {
                let mut iter = reader.samples::<f32>();
                while let Some(first) = iter.next() {
                    let mut sum = first.unwrap_or(0.0);
                    let mut count = 1usize;
                    for _ in 1..channels {
                        if let Some(s) = iter.next() {
                            sum += s.unwrap_or(0.0);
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
                    mono.push(s.unwrap_or(0) as f32 * inv_scale);
                }
            } else {
                let mut iter = reader.samples::<i32>();
                while let Some(first) = iter.next() {
                    let mut sum = first.unwrap_or(0) as f32;
                    let mut count = 1usize;
                    for _ in 1..channels {
                        if let Some(s) = iter.next() {
                            sum += s.unwrap_or(0) as f32;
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
    Ok(resample_linear(&mono, spec.sample_rate, 16_000))
}

pub fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || from == 0 || to == 0 || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n = (input.len() as f64 / ratio).floor() as usize;
    let last = input.len() - 1;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let x = i as f64 * ratio;
        let i0 = x as usize;
        let i1 = (i0 + 1).min(last);
        let f = (x - i0 as f64) as f32;
        out.push(input[i0] + (input[i1] - input[i0]) * f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_handles_identity_empty_and_downsampling() {
        assert_eq!(resample_linear(&[0.25, -0.5], 16_000, 16_000), vec![0.25, -0.5]);
        assert!(resample_linear(&[], 48_000, 16_000).is_empty());
        let ramp: Vec<f32> = (0..480).map(|i| i as f32 / 480.0).collect();
        let down = resample_linear(&ramp, 48_000, 16_000);
        assert_eq!(down.len(), 160);
        assert!((down[80] - 0.5).abs() < 1e-4);
    }
}
