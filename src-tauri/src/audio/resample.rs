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

    let filter = SincFilter::new(src_rate);
    let out_len = ((mono.len() as f64) * filter.ratio).round().max(1.0) as usize;
    (0..out_len).map(|i| filter.output(mono, 0, i)).collect()
}

struct SincFilter {
    ratio: f64,
    /// Anti-aliasing low-pass cutoff normalized to input Nyquist.
    cutoff: f64,
    /// Half-width of the windowed sinc kernel in source samples.
    half_taps: isize,
}

impl SincFilter {
    fn new(src_rate: u32) -> Self {
        let ratio = (TARGET_SAMPLE_RATE as f64) / (src_rate as f64);
        let cutoff = ratio.min(1.0);
        // Scale tap radius when downsampling so the low-pass filter stays sharp.
        let half_taps = ((12.0 / cutoff).ceil() as isize).clamp(12, 48);
        Self { ratio, cutoff, half_taps }
    }

    /// First and last source sample that output sample `i` depends on. Either can lie outside
    /// the recording.
    fn reach(&self, i: usize) -> (isize, isize) {
        let center = ((i as f64) / self.ratio).floor() as isize;
        (center - self.half_taps, center + self.half_taps)
    }

    /// Output sample `i`. `mono` holds the source samples from number `first` on.
    fn output(&self, mono: &[f32], first: usize, i: usize) -> f32 {
        let src_pos = (i as f64) / self.ratio;
        let half_taps_f = self.half_taps as f64;
        let (start, end) = self.reach(i);
        let start = start.max(first as isize);
        let end = end.min((first + mono.len()) as isize - 1);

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
            let x = PI * self.cutoff * delta;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };

            let weight = sinc * window;
            acc += (mono[j as usize - first] as f64) * weight;
            weight_sum += weight;
        }

        let sample = if weight_sum.abs() > 1e-12 {
            (acc / weight_sum) as f32
        } else {
            0.0
        };
        sample.clamp(-1.0, 1.0)
    }
}

/// `resample_to_16k` for sound that comes in piece by piece. Gives the same samples, but holds
/// back those that depend on sound still to come.
pub struct LiveResampler {
    src_rate: u32,
    filter: SincFilter,
    /// Source samples from number `first` on.
    source: Vec<f32>,
    first: usize,
    /// Number of the next output sample.
    next: usize,
}

impl LiveResampler {
    pub fn new(src_rate: u32) -> Self {
        Self {
            src_rate,
            filter: SincFilter::new(src_rate),
            source: Vec::new(),
            first: 0,
            next: 0,
        }
    }

    pub fn push(&mut self, mono: &[f32]) -> Vec<f32> {
        if self.src_rate == TARGET_SAMPLE_RATE {
            return mono.to_vec();
        }
        self.source.extend_from_slice(mono);
        let heard = (self.first + self.source.len()) as isize;
        let mut out = Vec::new();
        while self.filter.reach(self.next).1 < heard {
            out.push(self.filter.output(&self.source, self.first, self.next));
            self.next += 1;
        }
        let needed_from = self.filter.reach(self.next).0.max(0) as usize;
        let done = needed_from
            .saturating_sub(self.first)
            .min(self.source.len());
        self.source.drain(..done);
        self.first += done;
        out
    }
}

/// Converts a sample to 16-bit PCM.
pub fn to_pcm16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * (i16::MAX as f32)).round() as i16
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
            writer
                .write_sample(to_pcm16(sample))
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
