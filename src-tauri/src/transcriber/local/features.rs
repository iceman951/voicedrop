//! Mel features. `MelBank` sums the spectrum of windowed frames into mel bands. `LogMel` builds
//! the features NVIDIA NeMo computes on top: pre-emphasis, centred frames, natural log.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

/// Samples between two frames.
pub const HOP: usize = 160;
const SAMPLE_RATE: f64 = 16_000.0;
const N_FFT: usize = 512;
const WINDOW: usize = 400;
const PREEMPHASIS: f32 = 0.97;
const LOG_GUARD: f32 = 1.0 / (1 << 24) as f32;

pub struct MelBank {
    fft: Arc<dyn RealToComplex<f32>>,
    /// As long as a frame.
    window: Vec<f32>,
    n_mels: usize,
    /// `n_mels` rows of `window.len() / 2 + 1` weights.
    filters: Vec<f32>,
}

impl MelBank {
    pub fn new(window: Vec<f32>, n_mels: usize) -> Self {
        let n_fft = window.len();
        Self {
            fft: RealFftPlanner::new().plan_fft_forward(n_fft),
            window,
            n_mels,
            filters: mel_filters(n_mels, n_fft),
        }
    }

    /// Mel energies of the first `frames` frames, laid out as `[frames, n_mels]`.
    pub fn energies(&self, samples: &[f32], frames: usize) -> Vec<f32> {
        let n_fft = self.window.len();
        let n_bins = n_fft / 2 + 1;
        let mut energies = Vec::with_capacity(frames * self.n_mels);
        let mut input = self.fft.make_input_vec();
        let mut spectrum = self.fft.make_output_vec();
        let mut power = vec![0.0f32; n_bins];
        for t in 0..frames {
            let frame = &samples[t * HOP..t * HOP + n_fft];
            for ((dst, x), w) in input.iter_mut().zip(frame).zip(&self.window) {
                *dst = x * w;
            }
            self.fft
                .process(&mut input, &mut spectrum)
                .expect("FFT buffers have the planned size");
            for (p, c) in power.iter_mut().zip(&spectrum) {
                *p = c.norm_sqr();
            }
            for filter in self.filters.chunks_exact(n_bins) {
                energies.push(filter.iter().zip(&power).map(|(f, p)| f * p).sum());
            }
        }
        energies
    }
}

pub struct LogMel {
    bank: MelBank,
    /// Offline models get every band normalised over the whole clip, and reflections at its ends.
    /// Streaming models cannot look at the whole clip: they get raw values, and silence at the ends.
    offline: bool,
}

impl LogMel {
    pub fn offline(n_mels: usize) -> Self {
        Self::new(n_mels, true)
    }

    pub fn streaming(n_mels: usize) -> Self {
        Self::new(n_mels, false)
    }

    fn new(n_mels: usize, offline: bool) -> Self {
        // The 400-sample window is centred inside the 512-sample FFT frame.
        let offset = (N_FFT - WINDOW) / 2;
        let mut window = vec![0.0; N_FFT];
        for i in 0..WINDOW {
            let phase = std::f64::consts::TAU * i as f64 / (WINDOW - 1) as f64;
            window[offset + i] = (0.5 - 0.5 * phase.cos()) as f32;
        }
        Self {
            bank: MelBank::new(window, n_mels),
            offline,
        }
    }

    /// Returns `(features, frames)` with the features laid out as `[n_mels, frames]`.
    /// `samples` must be longer than half an FFT frame (256 samples).
    pub fn compute(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let pad = N_FFT / 2;
        assert!(samples.len() > pad, "audio is too short for one frame");

        let emphasised: Vec<f32> = std::iter::once(samples[0])
            .chain(samples.windows(2).map(|w| w[1] - PREEMPHASIS * w[0]))
            .collect();
        let n = emphasised.len();
        // Padding on both sides centres the frames.
        let mut padded = vec![0.0; n + 2 * pad];
        padded[pad..pad + n].copy_from_slice(&emphasised);
        if self.offline {
            for i in 0..pad {
                padded[i] = emphasised[pad - i];
                padded[pad + n + i] = emphasised[n - 2 - i];
            }
        }

        let frames = n / HOP + 1;
        let n_mels = self.bank.n_mels;
        let mut mel = vec![0.0f32; n_mels * frames];
        let energies = self.bank.energies(&padded, frames);
        for (t, row) in energies.chunks_exact(n_mels).enumerate() {
            for (m, energy) in row.iter().enumerate() {
                mel[m * frames + t] = (energy + LOG_GUARD).ln();
            }
        }
        if self.offline {
            mel.chunks_exact_mut(frames).for_each(normalise);
        }
        (mel, frames)
    }
}

/// Shifts and scales a band to zero mean and unit variance.
fn normalise(band: &mut [f32]) {
    let frames = band.len();
    let mean = band.iter().sum::<f32>() / frames as f32;
    let variance =
        band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (frames.max(2) - 1) as f32;
    let std = variance.sqrt() + 1e-5;
    band.iter_mut().for_each(|v| *v = (*v - mean) / std);
}

/// Slaney-style mel filterbank (the librosa default): linear below 1 kHz, logarithmic above, area-normalised.
fn mel_filters(n_mels: usize, n_fft: usize) -> Vec<f32> {
    const LINEAR_STEP: f64 = 200.0 / 3.0;
    const BREAK_HZ: f64 = 1000.0;
    const BREAK_MEL: f64 = BREAK_HZ / LINEAR_STEP;
    let log_step = 6.4f64.ln() / 27.0;

    let nyquist = SAMPLE_RATE / 2.0;
    let max_mel = BREAK_MEL + (nyquist / BREAK_HZ).ln() / log_step;
    let edges: Vec<f64> = (0..n_mels + 2)
        .map(|i| {
            let mel = max_mel * i as f64 / (n_mels + 1) as f64;
            if mel < BREAK_MEL {
                mel * LINEAR_STEP
            } else {
                BREAK_HZ * ((mel - BREAK_MEL) * log_step).exp()
            }
        })
        .collect();

    let n_bins = n_fft / 2 + 1;
    let mut filters = Vec::with_capacity(n_mels * n_bins);
    for edge in edges.windows(3) {
        let (low, centre, high) = (edge[0], edge[1], edge[2]);
        for bin in 0..n_bins {
            let hz = bin as f64 * SAMPLE_RATE / n_fft as f64;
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

    fn tones() -> Vec<f32> {
        (0..16_000)
            .map(|i| (i as f32 * 0.05).sin() * 0.3 + (i as f32 * 0.31).sin() * 0.1)
            .collect()
    }

    #[test]
    fn offline_features_have_expected_shape_and_are_normalised() {
        let (mel, frames) = LogMel::offline(80).compute(&tones());
        assert_eq!(frames, 101);
        assert_eq!(mel.len(), 80 * frames);
        for band in mel.chunks_exact(frames) {
            let mean = band.iter().sum::<f32>() / frames as f32;
            assert!(mean.abs() < 1e-3, "band mean {mean}");
        }
    }

    #[test]
    fn streaming_features_do_not_depend_on_later_sound() {
        let samples = tones();
        let features = LogMel::streaming(128);
        let (whole, whole_frames) = features.compute(&samples);
        let (start, start_frames) = features.compute(&samples[..8000]);
        assert_eq!(whole.len(), 128 * whole_frames);
        for band in 0..128 {
            // Frame 40 ends before sample 8000, so both runs saw the same audio for it.
            assert_eq!(whole[band * whole_frames + 40], start[band * start_frames + 40]);
        }
    }
}
