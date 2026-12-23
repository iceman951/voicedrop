//! OpenThai2.1 ASR Edge: FastConformer encoder + Token-and-Duration Transducer.
//! Greedy decoding mirrors `onnx/edge_onnx.py` from the model repository.

use std::path::Path;

use anyhow::Result;
use ort::session::Session;
use ort::value::Tensor;

use super::features::LogMel;
use super::tokenizer::Tokenizer;
use super::{argmax, open_session, LocalEngine};

// Fixed by the model (`onnx/meta.json`).
const N_MELS: usize = 80;
const BLANK: usize = 2048;
/// The last logits choose how many encoder frames to advance: 0, 1, 2, 3 or 4.
const DURATION_COUNT: usize = 5;
const MAX_SYMBOLS_PER_FRAME: usize = 10;
const STATE_SIZE: usize = 640;

pub struct OpenThaiEdge {
    features: LogMel,
    encoder: Session,
    decoder: Session,
    tokenizer: Tokenizer,
}

impl OpenThaiEdge {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        Ok(Self {
            features: LogMel::offline(N_MELS),
            encoder: open_session(&dir.join("encoder.onnx"), threads)?,
            // A tiny graph called once per token: extra threads only add overhead.
            decoder: open_session(&dir.join("decoder_joint.onnx"), 1)?,
            tokenizer: Tokenizer::load(&dir.join("tokenizer.model"))?,
        })
    }
}

impl LocalEngine for OpenThaiEdge {
    fn max_chunk_seconds(&self) -> f32 {
        300.0
    }

    fn transcribe(&mut self, samples: &[f32], _language: Option<&str>) -> Result<String> {
        let (mel, frames) = self.features.compute(samples);
        let encoded = self.encoder.run(ort::inputs![
            "audio_signal" => Tensor::from_array(([1, N_MELS, frames], mel))?,
            "length" => Tensor::from_array(([1], vec![frames as i64]))?,
        ])?;
        let (shape, encoder_out) = encoded["outputs"].try_extract_tensor::<f32>()?;
        let (dim, stride) = (shape[1] as usize, shape[2] as usize);
        let encoded_len = encoded["encoded_lengths"].try_extract_tensor::<i64>()?.1[0] as usize;
        let total = encoded_len.min(stride);

        let mut hidden = vec![0.0f32; STATE_SIZE];
        let mut cell = vec![0.0f32; STATE_SIZE];
        let mut last_token = BLANK;
        let mut tokens = Vec::new();
        let mut t = 0;
        while t < total {
            // The encoder output is [1, dim, time]; gather one time step.
            let frame: Vec<f32> = (0..dim).map(|d| encoder_out[d * stride + t]).collect();
            let mut emitted = 0;
            while emitted < MAX_SYMBOLS_PER_FRAME {
                let out = self.decoder.run(ort::inputs![
                    "encoder_outputs" => Tensor::from_array(([1, dim, 1], frame.clone()))?,
                    "targets" => Tensor::from_array(([1, 1], vec![last_token as i32]))?,
                    "target_length" => Tensor::from_array(([1], vec![1i32]))?,
                    "input_states_1" => Tensor::from_array(([1, 1, STATE_SIZE], hidden.clone()))?,
                    "input_states_2" => Tensor::from_array(([1, 1, STATE_SIZE], cell.clone()))?,
                ])?;
                let logits = out["outputs"].try_extract_tensor::<f32>()?.1;
                let (token_logits, duration_logits) =
                    logits.split_at(logits.len() - DURATION_COUNT);
                let token = argmax(token_logits);
                let skip = argmax(duration_logits);

                if token != BLANK {
                    tokens.push(token);
                    last_token = token;
                    hidden.copy_from_slice(out["output_states_1"].try_extract_tensor::<f32>()?.1);
                    cell.copy_from_slice(out["output_states_2"].try_extract_tensor::<f32>()?.1);
                } else if skip == 0 {
                    // A blank that stays on this frame would repeat forever: move on.
                    emitted = MAX_SYMBOLS_PER_FRAME;
                    break;
                }
                emitted += 1;
                t += skip;
                if skip != 0 {
                    break;
                }
            }
            if emitted == MAX_SYMBOLS_PER_FRAME {
                t += 1;
            }
        }
        Ok(self.tokenizer.decode(&tokens))
    }
}
