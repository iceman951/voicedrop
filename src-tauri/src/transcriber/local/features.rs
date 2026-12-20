//! Log-mel features as NVIDIA NeMo computes them: pre-emphasis, centred STFT
//! with a Hann window, Slaney mel bands, natural log, per-band normalisation.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

pub const N_MELS: usize = 80;
const SAMPLE_RATE: f64 = 16_000.0;
const N_FFT: usize = 512;
const N_BINS: usize = N_FFT / 2 + 1;
const WINDOW: usize = 400;
const HOP: usize = 160;
const PREEMPHASIS: f32 = 0.97;
const LOG_GUARD: f32 = 1.0 / (1 << 24) as f32;

pub struct LogMel {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// `N_MELS` rows of `N_BINS` weights.
    filters: Vec<f32>,
}

impl LogMel {
    pub fn new() -> Self {
        // The 400-sample window is centred inside the 512-sample FFT frame.
        let offset = (N_FFT - WINDOW) / 2;
        let mut window = vec![0.0; N_FFT];
        for i in 0..WINDOW {
            let phase = std::f64::consts::TAU * i as f64 / (WINDOW - 1) as f64;
            window[offset + i] = (0.5 - 0.5 * phase.cos()) as f32;
        }
        Self {
            fft: RealFftPlanner::new().plan_fft_forward(N_FFT),
            window,
            filters: mel_filters(),
        }
    }

    /// Returns `(features, frames)` with the features laid out as `[N_MELS, frames]`.
    /// `samples` must be longer than half an FFT frame (256 samples).
    pub fn compute(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let pad = N_FFT / 2;
        assert!(samples.len() > pad, "audio is too short for one frame");

        let emphasised: Vec<f32> = std::iter::once(samples[0])
            .chain(samples.windows(2).map(|w| w[1] - PREEMPHASIS * w[0]))
            .collect();
        let n = emphasised.len();
        // Reflect padding on both sides centres the frames.
        let mut padded = Vec::with_capacity(n + 2 * pad);
        padded.extend((1..=pad).rev().map(|i| emphasised[i]));
        padded.extend_from_slice(&emphasised);
        padded.extend((0..pad).map(|i| emphasised[n - 2 - i]));

        let frames = n / HOP + 1;
        let mut mel = vec![0.0f32; N_MELS * frames];
        let mut input = self.fft.make_input_vec();
        let mut spectrum = self.fft.make_output_vec();
        let mut power = [0.0f32; N_BINS];
        for t in 0..frames {
            let frame = &padded[t * HOP..t * HOP + N_FFT];
            for ((dst, x), w) in input.iter_mut().zip(frame).zip(&self.window) {
                *dst = x * w;
            }
            self.fft
                .process(&mut input, &mut spectrum)
                .expect("FFT buffers have the planned size");
            for (p, c) in power.iter_mut().zip(&spectrum) {
                *p = c.norm_sqr();
            }
            for (m, filter) in self.filters.chunks_exact(N_BINS).enumerate() {
                let energy: f32 = filter.iter().zip(&power).map(|(f, p)| f * p).sum();
                mel[m * frames + t] = (energy + LOG_GUARD).ln();
            }
        }

        for band in mel.chunks_exact_mut(frames) {
            let mean = band.iter().sum::<f32>() / frames as f32;
            let variance =
                band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (frames.max(2) - 1) as f32;
            let std = variance.sqrt() + 1e-5;
            band.iter_mut().for_each(|v| *v = (*v - mean) / std);
        }
        (mel, frames)
    }
}

/// Slaney-style mel filterbank (the librosa default): linear below 1 kHz, logarithmic above, area-normalised.
fn mel_filters() -> Vec<f32> {
    const LINEAR_STEP: f64 = 200.0 / 3.0;
    const BREAK_HZ: f64 = 1000.0;
    const BREAK_MEL: f64 = BREAK_HZ / LINEAR_STEP;
    let log_step = 6.4f64.ln() / 27.0;

    let nyquist = SAMPLE_RATE / 2.0;
    let max_mel = BREAK_MEL + (nyquist / BREAK_HZ).ln() / log_step;
    let edges: Vec<f64> = (0..N_MELS + 2)
        .map(|i| {
            let mel = max_mel * i as f64 / (N_MELS + 1) as f64;
            if mel < BREAK_MEL {
                mel * LINEAR_STEP
            } else {
                BREAK_HZ * ((mel - BREAK_MEL) * log_step).exp()
            }
        })
        .collect();

    let mut filters = Vec::with_capacity(N_MELS * N_BINS);
    for edge in edges.windows(3) {
        let (low, centre, high) = (edge[0], edge[1], edge[2]);
        for bin in 0..N_BINS {
            let hz = bin as f64 * SAMPLE_RATE / N_FFT as f64;
            let rising = (hz - low) / (centre - low);
            let falling = (high - hz) / (high - centre);
            let weight = rising.min(falling).max(0.0) * 2.0 / (high - low);
            filters.push(weight as f32);
        }
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_have_expected_shape_and_are_normalised() {
        let samples: Vec<f32> = (0..16_000)
            .map(|i| (i as f32 * 0.05).sin() * 0.3 + (i as f32 * 0.31).sin() * 0.1)
            .collect();
        let (mel, frames) = LogMel::new().compute(&samples);
        assert_eq!(frames, 101);
        assert_eq!(mel.len(), N_MELS * frames);
        for band in mel.chunks_exact(frames) {
            let mean = band.iter().sum::<f32>() / frames as f32;
            assert!(mean.abs() < 1e-3, "band mean {mean}");
        }
    }
}
