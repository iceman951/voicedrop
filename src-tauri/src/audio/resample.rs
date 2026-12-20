use std::f64::consts::PI;
use std::io::Cursor;

use anyhow::{Context, Result};
use hound::{SampleFormat, WavSpec, WavWriter};

/// Target Whisper/ASR sample rate: 16 kHz.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Downmixes interleaved multi-channel audio (`f32` in `[-1.0, 1.0]`) into mono.
pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }

    let frame_count = interleaved.len() / channels;
    let inv_ch = 1.0 / (channels as f32);
    let mut mono = Vec::with_capacity(frame_count);

    for frame in interleaved.chunks_exact(channels) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push(sum * inv_ch);
    }

    mono
}

/// Resamples mono `f32` audio from `src_rate` Hz to 16 kHz using a
/// Blackman-windowed sinc low-pass filter to prevent aliasing when downsampling
/// from native hardware rates (e.g., 44.1 kHz or 48 kHz).
pub fn resample_to_16k(mono: &[f32], src_rate: u32) -> Vec<f32> {
    if mono.is_empty() || src_rate == 0 {
        return Vec::new();
    }
    if src_rate == TARGET_SAMPLE_RATE {
        return mono.to_vec();
    }

    let ratio = (TARGET_SAMPLE_RATE as f64) / (src_rate as f64);
    let out_len = ((mono.len() as f64) * ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);

    // Anti-aliasing low-pass cutoff normalized to input Nyquist.
    let cutoff = ratio.min(1.0);
    // Half-width of the windowed sinc kernel in source samples.
    // Scale tap radius when downsampling so the low-pass filter stays sharp.
    let half_taps = ((12.0 / cutoff).ceil() as isize).clamp(12, 48);
    let half_taps_f = half_taps as f64;
    let src_len = mono.len() as isize;

    for i in 0..out_len {
        let src_pos = (i as f64) / ratio;
        let center = src_pos.floor() as isize;
        let start = (center - half_taps).max(0);
        let end = (center + half_taps).min(src_len - 1);

        let mut acc = 0.0_f64;
        let mut weight_sum = 0.0_f64;

        for j in start..=end {
            let delta = (j as f64) - src_pos;
            let norm = delta / half_taps_f;
            if norm.abs() >= 1.0 {
                continue;
            }

            // Blackman window over [-half_taps, +half_taps]
            let w_phase = PI * (norm + 1.0);
            let window = 0.42 - 0.5 * w_phase.cos() + 0.08 * (2.0 * w_phase).cos();

            // Scaled sinc(cutoff * delta)
            let x = PI * cutoff * delta;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };

            let weight = sinc * window;
            acc += (mono[j as usize] as f64) * weight;
            weight_sum += weight;
        }

        let sample = if weight_sum.abs() > 1e-12 {
            (acc / weight_sum) as f32
        } else {
            0.0
        };
        out.push(sample.clamp(-1.0, 1.0));
    }

    out
}

/// Encodes 16 kHz mono `f32` samples into an in-memory 16-bit PCM WAV buffer.
pub fn encode_wav_16k_mono_pcm16(samples_16k: &[f32]) -> Result<Vec<u8>> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };

    let mut cursor = Cursor::new(Vec::<u8>::with_capacity(44 + samples_16k.len() * 2));
    {
        let mut writer =
            WavWriter::new(&mut cursor, spec).context("Failed to initialize WAV writer")?;
        for &sample in samples_16k {
            let clamped = sample.clamp(-1.0, 1.0);
            let pcm = (clamped * (i16::MAX as f32)).round() as i16;
            writer
                .write_sample(pcm)
                .context("Failed to write PCM sample")?;
        }
        writer.finalize().context("Failed to finalize WAV header")?;
    }

    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_to_mono() {
        let stereo = vec![1.0_f32, -1.0, 0.5, 0.5, -0.4, -0.2];
        let mono = downmix_to_mono(&stereo, 2);
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.0).abs() < 1e-6);
        assert!((mono[1] - 0.5).abs() < 1e-6);
        assert!((mono[2] + 0.3).abs() < 1e-6);
    }

    #[test]
    fn resamples_48k_to_16k_length_and_dc() {
        let input = vec![0.25_f32; 4800]; // 100ms at 48kHz
        let output = resample_to_16k(&input, 48_000);
        assert_eq!(output.len(), 1600); // 100ms at 16kHz
        for &s in &output[100..1500] {
            assert!((s - 0.25).abs() < 1e-3, "unexpected sample value: {s}");
        }
    }

    #[test]
    fn encodes_valid_wav_header() {
        let samples = vec![0.0_f32, 0.5, -0.5, 1.0, -1.0];
        let wav = encode_wav_16k_mono_pcm16(&samples).expect("wav encode failed");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + samples.len() * 2);
    }
}
