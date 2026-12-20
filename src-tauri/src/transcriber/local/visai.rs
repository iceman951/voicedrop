//! VISAI OpenSpeech: FastConformer encoder with a CTC head and an attention
//! decoder. The encoder graph takes raw 16 kHz audio. Greedy decoding follows
//! VISAI's Apache-2.0 reference server
//! (https://github.com/visai-ai/visai-openspeech-inference-server).

use std::path::Path;

use anyhow::{anyhow, Result};
use ort::memory::Allocator;
use ort::session::{Session, SessionInputValue, SessionOutputs};
use ort::value::{DynValue, Tensor};

use super::tokenizer::Tokenizer;
use super::{open_session, LocalEngine};

// Fixed by the model (`spec.json`).
const CTC_BLANK: i64 = 0;
const END_OF_TEXT: i64 = 3;
const FIRST_BYTE_ID: i64 = 256;
const TIMESTAMP_IDS: std::ops::Range<i64> = 512..888;
/// Text positions start here; prompt tokens use the positions below it.
const TEXT_POSITION: usize = 64;
const MAX_NEW_TOKENS: usize = 448;
const LAYERS: usize = 6;
const HEADS: usize = 12;
const HEAD_DIM: usize = 64;

pub struct VisaiOpenSpeech {
    encoder: Session,
    cross: Session,
    decoder: Session,
    tokenizer: Tokenizer,
}

impl VisaiOpenSpeech {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        Ok(Self {
            encoder: open_session(&dir.join("encoder5.int8.onnx"), threads)?,
            cross: open_session(&dir.join("cross_kv3.int8.onnx"), threads)?,
            decoder: open_session(&dir.join("dec_lean_argmax.int8.onnx"), threads)?,
            tokenizer: Tokenizer::load(&dir.join("tokenizer.model"))?,
        })
    }
}

impl LocalEngine for VisaiOpenSpeech {
    fn max_chunk_seconds(&self) -> f32 {
        // The window length VISAI trains and serves the model with.
        30.0
    }

    fn transcribe(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        let mut encoded = self.encoder.run(ort::inputs![
            "audio" => Tensor::from_array(([1, samples.len()], samples.to_vec()))?,
            "audio_lens" => Tensor::from_array(([1], vec![samples.len() as i64]))?,
        ])?;
        let frames = encoded["enc_lens"].try_extract_tensor::<i64>()?.1[0] as usize;
        let ctc_tokens = {
            let ids = encoded["ctc_ids"].try_extract_tensor::<i64>()?.1;
            ctc_collapse(&ids[..frames.min(ids.len())])
        };
        if ctc_tokens.is_empty() {
            // The CTC head heard no speech. The attention decoder could still invent some.
            return Ok(String::new());
        }

        let enc = take(&mut encoded, "enc")?;
        let cross = self.cross.run(ort::inputs![
            "enc" => enc,
            "enc_lens" => Tensor::from_array(([1], vec![frames as i64]))?,
        ])?;

        // Self-attention cache: starts with zero time steps and grows by one per token.
        let cache_names: Vec<String> = ["k", "v"]
            .iter()
            .flat_map(|kind| (0..LAYERS).map(move |layer| format!("{kind}{layer}")))
            .collect();
        let mut cache: Vec<DynValue> = Vec::with_capacity(cache_names.len());
        for _ in &cache_names {
            let empty = Tensor::<f32>::new(&Allocator::default(), [1usize, HEADS, 0, HEAD_DIM])?;
            cache.push(empty.into_dyn());
        }

        let prompt = prompt_tokens(language);
        let mut output = Vec::new();
        let mut next = END_OF_TEXT;
        for step in 0..prompt.len() + MAX_NEW_TOKENS {
            let (token, position) = match prompt.get(step) {
                Some(&token) => (token, step),
                None if next == END_OF_TEXT => return Ok(to_text(&self.tokenizer, &output)),
                None => {
                    output.push(next);
                    (next, TEXT_POSITION + step - prompt.len())
                }
            };

            let mut inputs: Vec<(String, SessionInputValue<'_>)> = vec![
                ("tokens".into(), Tensor::from_array(([1, 1], vec![token]))?.into()),
                ("pos".into(), Tensor::from_array(([1], vec![position as i64]))?.into()),
            ];
            for (name, value) in cross.iter() {
                inputs.push((name.to_string(), value.into()));
            }
            for (name, value) in cache_names.iter().zip(cache.drain(..)) {
                inputs.push((format!("past_{name}"), value.into()));
            }

            let mut out = self.decoder.run(inputs)?;
            next = out["next_ids"].try_extract_tensor::<i64>()?.1[0];
            for name in &cache_names {
                cache.push(take(&mut out, &format!("present_{name}"))?);
            }
        }

        // The attention decoder never finished, which means it got stuck repeating itself. CTC cannot loop.
        tracing::warn!("VISAI decoder hit its token limit; using the CTC transcript instead");
        Ok(to_text(&self.tokenizer, &ctc_tokens))
    }
}

fn take(outputs: &mut SessionOutputs<'_>, name: &str) -> Result<DynValue> {
    outputs
        .remove(name)
        .ok_or_else(|| anyhow!("model output '{name}' is missing"))
}

fn to_text(tokenizer: &Tokenizer, ids: &[i64]) -> String {
    let kept: Vec<usize> = ids
        .iter()
        .filter(|id| **id >= FIRST_BYTE_ID && !TIMESTAMP_IDS.contains(*id))
        .map(|id| *id as usize)
        .collect();
    tokenizer.decode(&kept)
}

/// `<|sot|> [<|lang|>] <|transcribe|> <|noitn|> <|nopnc|> <|notimestamps|> <|nospeakerchange|>`.
/// Without a language tag the model detects the language itself.
fn prompt_tokens(language: Option<&str>) -> Vec<i64> {
    let language_tag = match language {
        Some("th") => Some(18),
        Some("en") => Some(19),
        Some("zh") => Some(20),
        _ => None,
    };
    std::iter::once(2)
        .chain(language_tag)
        .chain([12, 14, 16, 7, 9])
        .collect()
}

/// Merges repeated frames and drops blanks.
fn ctc_collapse(frames: &[i64]) -> Vec<i64> {
    let mut tokens = frames.to_vec();
    tokens.dedup();
    tokens.retain(|id| *id != CTC_BLANK);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctc_collapse_keeps_repeats_split_by_blank() {
        assert_eq!(ctc_collapse(&[0, 5, 5, 0, 5, 7, 7, 0]), vec![5, 5, 7]);
        assert!(ctc_collapse(&[0, 0, 0]).is_empty());
    }

    #[test]
    fn prompt_includes_only_supported_languages() {
        assert_eq!(prompt_tokens(Some("th")), vec![2, 18, 12, 14, 16, 7, 9]);
        assert_eq!(prompt_tokens(Some("ja")), prompt_tokens(None));
    }
}
