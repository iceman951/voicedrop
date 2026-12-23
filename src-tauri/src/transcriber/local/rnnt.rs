//! Cache-aware FastConformer transducers (RNNT) of the Nemotron Streaming family:
//! Genius-Tree Pruksa-Stream and NECTEC Pathumma ASR Streaming.
//!
//! Their encoders only ever look a fixed distance ahead, so running a finished recording through
//! them in one pass gives what a live stream would have given, chunk by chunk.

use std::path::Path;

use anyhow::{ensure, Context, Result};
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;

use super::features::LogMel;
use super::tokenizer::Tokenizer;
use super::{argmax, open_session, LocalEngine, SAMPLE_RATE};

// Fixed by both models.
const BLANK: usize = 2048;
const MAX_SYMBOLS_PER_FRAME: usize = 10;
const STATE_SHAPE: [usize; 3] = [2, 1, 640];
const STATE_SIZE: usize = 2 * 640;
/// Accuracy drops on long clips. Pruksa's own long-recording script cuts at this length too.
const MAX_CHUNK_SECONDS: f32 = 27.0;

/// Greedy search. `next(frame, accepted)` returns the best token for a frame; `accepted` is the
/// token that was just added to the transcript, starting with the blank that opens every one.
fn greedy(
    frames: usize,
    mut next: impl FnMut(usize, Option<usize>) -> Result<usize>,
) -> Result<Vec<usize>> {
    let mut tokens = Vec::new();
    let mut accepted = Some(BLANK);
    for frame in 0..frames {
        for _ in 0..MAX_SYMBOLS_PER_FRAME {
            let token = next(frame, accepted.take())?;
            if token == BLANK {
                break;
            }
            tokens.push(token);
            accepted = Some(token);
        }
    }
    Ok(tokens)
}

/// NeMo's standard export: log-mel features in, prediction and joint network in one graph.
pub struct Pruksa {
    features: LogMel,
    encoder: Session,
    decoder: Session,
    tokenizer: Tokenizer,
}

impl Pruksa {
    const N_MELS: usize = 128;

    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        let path = dir.join("tokens.txt");
        let table = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        // One `piece id` pair per line, in id order, with the blank last.
        let pieces = table
            .lines()
            .filter_map(|l| l.rsplit_once(' '))
            .map(|(piece, _)| piece);
        let tokenizer = Tokenizer::from_pieces(pieces);
        ensure!(
            tokenizer.piece_count() == BLANK + 1,
            "Unexpected vocabulary in {}",
            path.display()
        );
        Ok(Self {
            features: LogMel::streaming(Self::N_MELS),
            encoder: open_session(&dir.join("encoder_int8.onnx"), threads)?,
            // A tiny graph called once per token: extra threads only add overhead.
            decoder: open_session(&dir.join("decoder_joint_int8.onnx"), 1)?,
            tokenizer,
        })
    }

    /// The encoder looks 480 ms ahead. Without silence after the last word, that word gets cut off.
    /// Very short clips need a little before the first one as well.
    fn pad(samples: &[f32]) -> Vec<f32> {
        const TAIL: usize = SAMPLE_RATE * 64 / 100;
        const LEAD: usize = SAMPLE_RATE * 16 / 100;
        const SHORT: usize = SAMPLE_RATE * 12 / 10;
        let lead = if samples.len() < SHORT { LEAD } else { 0 };
        let mut padded = vec![0.0; lead + samples.len() + TAIL];
        padded[lead..lead + samples.len()].copy_from_slice(samples);
        padded
    }
}

impl LocalEngine for Pruksa {
    fn max_chunk_seconds(&self) -> f32 {
        MAX_CHUNK_SECONDS
    }

    fn transcribe(&mut self, samples: &[f32], _language: Option<&str>) -> Result<String> {
        let (mel, frames) = self.features.compute(&Self::pad(samples));
        let encoded = self.encoder.run(ort::inputs![
            "audio_signal" => Tensor::from_array(([1, Self::N_MELS, frames], mel))?,
            "length" => Tensor::from_array(([1], vec![frames as i64]))?,
        ])?;
        let (shape, encoder_out) = encoded["outputs"].try_extract_tensor::<f32>()?;
        let (dim, stride) = (shape[1] as usize, shape[2] as usize);
        let encoded_len = encoded["encoded_lengths"].try_extract_tensor::<i64>()?.1[0] as usize;

        let decoder = &mut self.decoder;
        let mut last_token = BLANK;
        let (mut hidden, mut cell) = (vec![0.0f32; STATE_SIZE], vec![0.0f32; STATE_SIZE]);
        // The state after `last_token` only counts once the token the graph suggests is accepted.
        let (mut next_hidden, mut next_cell) = (hidden.clone(), cell.clone());
        let tokens = greedy(encoded_len.min(stride), |t, accepted| {
            if let Some(token) = accepted {
                last_token = token;
                hidden.copy_from_slice(&next_hidden);
                cell.copy_from_slice(&next_cell);
            }
            // The encoder output is [1, dim, time]; gather one time step.
            let frame: Vec<f32> = (0..dim).map(|d| encoder_out[d * stride + t]).collect();
            let out = decoder.run(ort::inputs![
                "encoder_outputs" => Tensor::from_array(([1, dim, 1], frame))?,
                "targets" => Tensor::from_array(([1, 1], vec![last_token as i32]))?,
                "target_length" => Tensor::from_array(([1], vec![1i32]))?,
                "input_states_1" => Tensor::from_array((STATE_SHAPE, hidden.clone()))?,
                "input_states_2" => Tensor::from_array((STATE_SHAPE, cell.clone()))?,
            ])?;
            next_hidden.copy_from_slice(out["output_states_1"].try_extract_tensor::<f32>()?.1);
            next_cell.copy_from_slice(out["output_states_2"].try_extract_tensor::<f32>()?.1);
            Ok(argmax(out["outputs"].try_extract_tensor::<f32>()?.1))
        })?;
        Ok(self.tokenizer.decode(&tokens))
    }
}

/// An export whose encoder takes raw audio, with separate prediction and joint networks.
pub struct Pathumma {
    encoder: Session,
    decoder: Session,
    joiner: Session,
    tokenizer: Tokenizer,
}

#[derive(Deserialize)]
struct Vocabulary {
    pieces: Vec<String>,
    blank: usize,
}

impl Pathumma {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        let path = dir.join("vocab.json");
        let json =
            std::fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
        let vocabulary: Vocabulary = serde_json::from_slice(&json)
            .with_context(|| format!("Invalid vocabulary {}", path.display()))?;
        ensure!(
            vocabulary.blank == BLANK,
            "Unexpected vocabulary in {}",
            path.display()
        );
        Ok(Self {
            encoder: open_session(&dir.join("encoder_q8.onnx"), threads)?,
            decoder: open_session(&dir.join("decoder.onnx"), 1)?,
            joiner: open_session(&dir.join("joiner.onnx"), 1)?,
            tokenizer: Tokenizer::from_pieces(vocabulary.pieces),
        })
    }
}

impl LocalEngine for Pathumma {
    fn max_chunk_seconds(&self) -> f32 {
        MAX_CHUNK_SECONDS
    }

    fn transcribe(&mut self, samples: &[f32], _language: Option<&str>) -> Result<String> {
        let encoded = self.encoder.run(ort::inputs![
            "audio" => Tensor::from_array(([1, samples.len()], samples.to_vec()))?,
            "audio_lens" => Tensor::from_array(([1], vec![samples.len() as i64]))?,
        ])?;
        let (shape, encoder_out) = encoded["enc"].try_extract_tensor::<f32>()?;
        let (stride, dim) = (shape[1] as usize, shape[2] as usize);
        let encoded_len = encoded["enc_lens"].try_extract_tensor::<i64>()?.1[0] as usize;

        let (decoder, joiner) = (&mut self.decoder, &mut self.joiner);
        let (mut hidden, mut cell) = (vec![0.0f32; STATE_SIZE], vec![0.0f32; STATE_SIZE]);
        let mut predicted = Vec::new();
        let tokens = greedy(encoded_len.min(stride), |t, accepted| {
            if let Some(token) = accepted {
                let out = decoder.run(ort::inputs![
                    "token" => Tensor::from_array(([1, 1], vec![token as i64]))?,
                    "h" => Tensor::from_array((STATE_SHAPE, hidden.clone()))?,
                    "c" => Tensor::from_array((STATE_SHAPE, cell.clone()))?,
                ])?;
                predicted = out["dec"].try_extract_tensor::<f32>()?.1.to_vec();
                hidden.copy_from_slice(out["h_out"].try_extract_tensor::<f32>()?.1);
                cell.copy_from_slice(out["c_out"].try_extract_tensor::<f32>()?.1);
            }
            let frame = encoder_out[t * dim..(t + 1) * dim].to_vec();
            let out = joiner.run(ort::inputs![
                "enc" => Tensor::from_array(([1, dim], frame))?,
                "dec" => Tensor::from_array(([1, predicted.len()], predicted.clone()))?,
            ])?;
            Ok(argmax(out["logits"].try_extract_tensor::<f32>()?.1))
        })?;
        Ok(self.tokenizer.decode(&tokens))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greedy_reports_each_accepted_token_once_and_never_loops() {
        // Frame 0 holds two tokens, frame 1 none, and frame 2 a token that would repeat forever.
        let mut script = vec![7, 8, BLANK, BLANK].into_iter();
        let mut seen = Vec::new();
        let tokens = greedy(3, |frame, accepted| {
            seen.push((frame, accepted));
            Ok(script.next().unwrap_or(9))
        })
        .expect("search");
        assert_eq!(tokens[..2], [7, 8]);
        assert_eq!(tokens[2..], [9; MAX_SYMBOLS_PER_FRAME]);
        assert_eq!(
            seen[..5],
            [
                (0, Some(BLANK)),
                (0, Some(7)),
                (0, Some(8)),
                (1, None),
                (2, None)
            ]
        );
    }

    #[test]
    fn pruksa_padding_keeps_the_audio() {
        let short = Pruksa::pad(&[1.0; 1600]);
        assert_eq!(short.len(), 2560 + 1600 + 10_240);
        assert_eq!(short.iter().sum::<f32>(), 1600.0);
        assert_eq!(Pruksa::pad(&[1.0; 32_000]).len(), 32_000 + 10_240);
    }
}
