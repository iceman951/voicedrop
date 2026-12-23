//! Paxa PoopeyASR 50M, read the way its live stream reads it. A frame network turns 20 ms frames
//! into states, a classifier marks the frames where a syllable ends, and a reader spells out each
//! syllable. Follows `Stream` in Paxa's Apache-2.0 reference code, src/poopeyasr/infer.py
//! (https://github.com/paxalabs/paxa-poopeyasr).
//!
//! The stream advances in 640 ms chunks. Each chunk goes through the frame network twice: when it
//! arrives, and again together with the chunk after it, which makes its states final. The
//! syllables heard in a chunk are read as soon as it arrives, and once more when its states are
//! final.

use std::ops::Range;
use std::path::Path;

use anyhow::{Context, Result};
use ort::memory::Allocator;
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;

use super::features::{MelBank, HOP};
use super::{argmax, open_session, LocalEngine, SAMPLE_RATE};

// Fixed by the model (`config.json`).
const N_FFT: usize = 400;
const N_MELS: usize = 128;
/// Size of a frame state.
const DIM: usize = 384;
const LAYERS: usize = 8;
/// Frames in a chunk. A frame is 20 ms, or two mel rows.
const CHUNK: usize = 32;
/// Chunks before its own that a frame sees.
const CHUNKS_BACK: usize = 12;
/// Frames before its own that the position network needs.
const POSITION_FRAMES: usize = 30;
/// Syllables before the new ones that the reader sees.
const SYLLABLES_BACK: usize = 8;
/// Character places per syllable: 6, plus 2 for every 12 frames, at most 12.
const MIN_PLACES: usize = 6;
const MAX_PLACES: usize = 12;
/// Characters 0 and 1 are the CTC blank and the unknown character.
const FIRST_CHAR: usize = 2;

pub struct PoopeyAsr {
    mel: MelBank,
    front: Session,
    positions: Session,
    frame_encoder: Session,
    cut: Session,
    reader: Session,
    chars: Vec<String>,
}

#[derive(Deserialize)]
struct Config {
    chars: Vec<String>,
}

impl PoopeyAsr {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        let path = dir.join("config.json");
        let json =
            std::fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
        let config: Config = serde_json::from_slice(&json)
            .with_context(|| format!("Invalid model config {}", path.display()))?;
        let window = (0..N_FFT)
            .map(|i| std::f64::consts::TAU * i as f64 / N_FFT as f64)
            .map(|phase| (0.5 - 0.5 * phase.cos()) as f32)
            .collect();
        Ok(Self {
            mel: MelBank::new(window, N_MELS),
            // Small graphs: extra threads only add overhead.
            front: open_session(&dir.join("front.fp32.onnx"), 1)?,
            positions: open_session(&dir.join("pos.fp32.onnx"), 1)?,
            cut: open_session(&dir.join("cut.fp32.onnx"), 1)?,
            frame_encoder: open_session(&dir.join("frame_encoder.int8.onnx"), threads)?,
            reader: open_session(&dir.join("syllable_reader.int8.onnx"), threads)?,
            chars: config.chars,
        })
    }

    /// Mel rows to frames, before positions. `base` is the frame that `mel` starts at; `limit` is
    /// the number of frames with sound in them.
    fn run_front(&mut self, mel: Vec<f32>, base: usize, limit: usize) -> Result<Vec<f32>> {
        let rows = mel.len() / N_MELS;
        let out = self.front.run(ort::inputs![
            "mel" => Tensor::from_array(([1, rows, N_MELS], mel))?,
            "olen" => Tensor::from_array(([0usize; 0], vec![limit as i64]))?,
            "base" => Tensor::from_array(([0usize; 0], vec![base as i64]))?,
        ])?;
        Ok(out["proj"].try_extract_tensor::<f32>()?.1.to_vec())
    }

    fn add_positions(&mut self, frames: &[f32]) -> Result<Vec<f32>> {
        let out = self.positions.run(ort::inputs![
            "proj" => Tensor::from_array(([1, frames.len() / DIM, DIM], frames.to_vec()))?,
        ])?;
        Ok(out["h"].try_extract_tensor::<f32>()?.1.to_vec())
    }

    /// Whether a syllable ends at each frame. That takes the frame after it too, which is zeros
    /// after the `last` one; before the end of the stream the verdict on the last frame waits.
    fn syllable_ends(&mut self, states: &[f32], last: bool) -> Result<Vec<bool>> {
        let frames = states.len() / DIM;
        let pairs = if last {
            frames
        } else {
            frames.saturating_sub(1)
        };
        let mut verdicts = Vec::with_capacity(frames);
        if pairs > 0 {
            let mut input = Vec::with_capacity(pairs * 2 * DIM);
            for t in 0..pairs {
                input.extend_from_slice(&states[t * DIM..((t + 2) * DIM).min(states.len())]);
                input.resize((t + 1) * 2 * DIM, 0.0);
            }
            let out = self.cut.run(ort::inputs![
                "pair" => Tensor::from_array(([pairs, 2 * DIM], input))?,
            ])?;
            // Two scores per frame: for reading whole clips, and for streams.
            let scores = out["logits"].try_extract_tensor::<f32>()?.1;
            verdicts.extend(scores.chunks_exact(2).map(|s| s[1] > 0.0));
        }
        verdicts.resize(frames, false);
        Ok(verdicts)
    }

    /// The best character for every place of every syllable, as `(syllable, character)`.
    /// `ends` holds the last frame of each syllable in `states`.
    fn read_syllables(&mut self, states: &[f32], ends: &[usize]) -> Result<Vec<(usize, usize)>> {
        let (frames, count) = (states.len() / DIM, ends.len());
        let mut membership = vec![0.0f32; frames * count];
        let (mut syllables, mut places) = (Vec::new(), Vec::new());
        let mut start = 0;
        for (k, &end) in ends.iter().enumerate() {
            // Sound after the last syllable end belongs to the last syllable.
            let stop = if k + 1 == count { frames } else { end + 1 };
            (start..stop).for_each(|t| membership[t * count + k] = 1.0);
            for place in 0..place_count(stop - start) {
                syllables.push(k as i64);
                places.push(place as i64);
            }
            start = stop;
        }
        let total = places.len();
        let out = self.reader.run(ort::inputs![
            "h" => Tensor::from_array(([1, frames, DIM], states.to_vec()))?,
            "oh" => Tensor::from_array(([frames, count], membership))?,
            "slot_idx" => Tensor::from_array(([total], syllables.clone()))?,
            "rep_idx" => Tensor::from_array(([total], places))?,
        ])?;
        let logits = out["logits"].try_extract_tensor::<f32>()?.1;
        Ok(syllables
            .iter()
            .zip(logits.chunks_exact(logits.len() / total))
            .map(|(k, scores)| (*k as usize, argmax(scores)))
            .collect())
    }

    fn to_text(&self, chars: &[usize]) -> String {
        ctc_collapse(chars)
            .filter_map(|c| self.chars.get(c))
            .map(String::as_str)
            .collect::<String>()
            .trim()
            .to_string()
    }
}

impl LocalEngine for PoopeyAsr {
    fn max_chunk_seconds(&self) -> f32 {
        // A stream has no limit of its own; this one keeps memory use bounded.
        300.0
    }

    fn transcribe(&mut self, samples: &[f32], _language: Option<&str>) -> Result<String> {
        self.read_live(&mut LiveReading::default(), samples, true)
    }

    fn read_live(&mut self, reading: &mut LiveReading, more: &[f32], last: bool) -> Result<String> {
        let LiveReading {
            sound,
            chunks,
            stream,
        } = reading;
        let rows = (sound.heard + more.len()) / HOP;
        if last && rows < 2 {
            return Ok(String::new());
        }
        sound.push(&self.mel, more, last);

        let total = rows.div_ceil(2);
        let ready = if last {
            total.div_ceil(CHUNK) - 1
        } else {
            // A chunk also needs the frame after it.
            (sound.mel.len() / N_MELS).saturating_sub(2) / (2 * CHUNK)
        };
        while *chunks < ready {
            stream.read_chunk(self, &sound.mel, *chunks, None)?;
            *chunks += 1;
        }
        if last {
            stream.read_chunk(self, &sound.mel, *chunks, Some(total))?;
        }
        Ok(self.to_text(&[&stream.chars[..], &stream.tentative].concat()))
    }
}

/// How far the model is in a recording that may still be going on.
#[derive(Default)]
pub struct LiveReading {
    sound: Sound,
    /// Chunks read so far.
    chunks: usize,
    stream: Stream,
}

/// Turns sound into log10 mel rows as it comes in.
#[derive(Default)]
struct Sound {
    /// Samples so far.
    heard: usize,
    /// Sound from the start of the next mel row on.
    pending: Vec<f32>,
    /// Whether `pending` has got the reflection that goes before the first sample.
    reflected: bool,
    /// Finished rows, `[rows, N_MELS]`.
    mel: Vec<f32>,
}

impl Sound {
    /// Adds the rows that `more` completes. The `last` sound completes the row past the end too.
    fn push(&mut self, bank: &MelBank, more: &[f32], last: bool) {
        // Rows are centred: half a frame of reflection goes on both sides of the recording.
        let pad = N_FFT / 2;
        self.heard += more.len();
        self.pending.extend_from_slice(more);
        if last {
            // Zeros up to a whole second.
            let silence = self.heard.next_multiple_of(SAMPLE_RATE) - self.heard;
            self.pending.resize(self.pending.len() + silence, 0.0);
        }
        if !self.reflected && self.pending.len() > pad {
            let reflection: Vec<f32> = self.pending[1..=pad].iter().rev().copied().collect();
            self.pending.splice(0..0, reflection);
            self.reflected = true;
        }

        let rows = if last {
            let end = self.pending.len();
            self.pending.extend_from_within(end - 1 - pad..end - 1);
            self.pending[end..].reverse();
            self.heard / HOP + 1 - self.mel.len() / N_MELS
        } else if self.reflected && self.pending.len() >= N_FFT {
            (self.pending.len() - N_FFT) / HOP + 1
        } else {
            0
        };
        let energies = bank.energies(&self.pending, rows);
        self.mel
            .extend(energies.iter().map(|e| e.max(1e-10).log10()));
        self.pending.drain(..rows * HOP);
    }
}

/// What a stream keeps from chunk to chunk.
#[derive(Default)]
struct Stream {
    /// Loudest mel value so far. Quiet values are raised to a floor below it.
    peak: Option<f32>,
    /// Mel rows that `peak` covers.
    rows_heard: usize,
    /// The front's output for every frame.
    fronts: Vec<f32>,
    /// Each layer's inputs for the chunks that later frames can still see.
    cache: [Vec<f32>; LAYERS],
    /// Final frame states.
    states: Vec<f32>,
    /// Whether a syllable ends at each frame, as judged so far.
    ends: Vec<bool>,
    /// Best character of every final character place.
    chars: Vec<usize>,
    /// The same for syllables whose states can still change.
    tentative: Vec<usize>,
}

impl Stream {
    /// Reads chunk `s`. `total` is the number of frames in the recording if this is the last chunk.
    fn read_chunk(
        &mut self,
        model: &mut PoopeyAsr,
        mel: &[f32],
        s: usize,
        total: Option<usize>,
    ) -> Result<()> {
        let last = total.is_some();
        // Frames that go through the frame network: the previous chunk again, and this one.
        let previous = s.saturating_sub(1) * CHUNK;
        let current = s * CHUNK;
        let end = total.unwrap_or(current + CHUNK);
        let settled = current - previous;

        // Two frames of run-up for the convolutions, and one frame past the end.
        let base = previous.saturating_sub(2);
        let row_end = 2 * (end + 1);
        let rows_available = if last {
            mel.len() / N_MELS - 1
        } else {
            row_end
        };
        let mut input = self.scaled_mel(mel, 2 * base..row_end.min(rows_available));
        input.resize((row_end - 2 * base) * N_MELS, 0.0);
        let front = model.run_front(input, base, total.unwrap_or(1_000_000_000))?;
        self.fronts.truncate(previous * DIM);
        self.fronts
            .extend_from_slice(&front[(previous - base) * DIM..(end - base) * DIM]);

        let run_up = previous.saturating_sub(POSITION_FRAMES);
        let positioned = model.add_positions(&self.fronts[run_up * DIM..end * DIM])?;
        let x = positioned[(previous - run_up) * DIM..].to_vec();
        let states = self.encode(model, x, previous, end, settled)?;
        self.states.extend_from_slice(&states[..settled * DIM]);
        let fresh = &states[settled * DIM..];

        // Judge again from the frame before the previous chunk on: its next frame has changed.
        let judge_from = previous.saturating_sub(1);
        let seen = [&self.states[judge_from * DIM..], fresh].concat();
        self.ends.truncate(judge_from);
        self.ends.extend(model.syllable_ends(&seen, last)?);

        let mut ends: Vec<usize> = (0..end).filter(|t| self.ends[*t]).collect();
        if last && ends.is_empty() {
            ends.push(end - 1);
        }
        let ended_before = |frame: usize| ends.iter().filter(|e| **e + 1 < frame).count();
        let already_read = ended_before(previous);
        let (visible, readable) = if last {
            (ends.len(), ends.len())
        } else {
            (ended_before(end), ended_before(current))
        };
        self.tentative.clear();
        if visible > already_read {
            let first = already_read.saturating_sub(SYLLABLES_BACK);
            let from = if first > 0 { ends[first - 1] + 1 } else { 0 };
            let to = if last { end } else { ends[visible - 1] + 1 };
            let heard = [&self.states[(from * DIM).min(self.states.len())..], fresh].concat();
            let local: Vec<usize> = ends[first..visible].iter().map(|e| e - from).collect();
            let read = model.read_syllables(&heard[..(to - from) * DIM], &local)?;
            for (syllable, char) in read {
                if syllable + first >= readable {
                    self.tentative.push(char);
                } else if syllable + first >= already_read {
                    self.chars.push(char);
                }
            }
        }
        Ok(())
    }

    /// Mel rows as the network wants them: limited to 8 below the loudest so far, then scaled.
    fn scaled_mel(&mut self, mel: &[f32], rows: Range<usize>) -> Vec<f32> {
        let heard = &mel[self.rows_heard.min(rows.end) * N_MELS..rows.end * N_MELS];
        self.peak = heard.iter().copied().chain(self.peak).reduce(f32::max);
        self.rows_heard = self.rows_heard.max(rows.end);
        let floor = self.peak.unwrap_or(0.0) - 8.0;
        mel[rows.start * N_MELS..rows.end * N_MELS]
            .iter()
            .map(|v| (v.max(floor) + 4.0) / 4.0)
            .collect()
    }

    /// Runs the frame network on frames `from..to` and keeps the layer inputs of the first
    /// `settled` ones, which will not change any more.
    fn encode(
        &mut self,
        model: &mut PoopeyAsr,
        x: Vec<f32>,
        from: usize,
        to: usize,
        settled: usize,
    ) -> Result<Vec<f32>> {
        let queries = to - from;
        let cached = self.cache[0].len() / DIM;
        let mut mask = Vec::with_capacity(queries * (cached + queries));
        for q in from..to {
            for k in from - cached..to {
                let visible = q / CHUNK <= k / CHUNK + CHUNKS_BACK;
                mask.push(if visible { 0.0f32 } else { -1e9 });
            }
        }
        let past_shape = [LAYERS, 1, cached, DIM];
        let past = if cached == 0 {
            Tensor::<f32>::new(&Allocator::default(), past_shape)?
        } else {
            Tensor::from_array((past_shape, self.cache.concat()))?
        };
        let out = model.frame_encoder.run(ort::inputs![
            "x" => Tensor::from_array(([1, queries, DIM], x))?,
            "mask" => Tensor::from_array(([1, 1, queries, cached + queries], mask))?,
            "past" => past,
        ])?;

        let inputs = out["layer_inputs"].try_extract_tensor::<f32>()?.1;
        for (cache, layer) in self
            .cache
            .iter_mut()
            .zip(inputs.chunks_exact(queries * DIM))
        {
            cache.extend_from_slice(&layer[..settled * DIM]);
            let excess = cache.len().saturating_sub(CHUNKS_BACK * CHUNK * DIM);
            cache.drain(..excess);
        }
        Ok(out["h"].try_extract_tensor::<f32>()?.1.to_vec())
    }
}

fn place_count(frames: usize) -> usize {
    (MIN_PLACES + 2 * (frames / 12)).min(MAX_PLACES)
}

/// Merges repeated places and drops blanks and unknown characters.
fn ctc_collapse(chars: &[usize]) -> impl Iterator<Item = usize> + '_ {
    let mut previous = 0;
    chars.iter().copied().filter(move |&c| {
        let is_new = c != previous && c >= FIRST_CHAR;
        previous = c;
        is_new
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctc_collapse_keeps_repeats_split_by_blank() {
        let collapsed: Vec<usize> = ctc_collapse(&[0, 5, 5, 0, 5, 1, 7, 7]).collect();
        assert_eq!(collapsed, [5, 5, 7]);
    }

    #[test]
    fn longer_syllables_get_more_places_up_to_a_limit() {
        assert_eq!(
            [1, 11, 12, 24, 36, 100].map(place_count),
            [6, 6, 8, 10, 12, 12]
        );
    }

    #[test]
    fn sound_in_pieces_gives_the_same_mel_rows() {
        let window = vec![1.0; N_FFT];
        let bank = MelBank::new(window, N_MELS);
        for len in [350, 401, 16_000, 40_123] {
            let samples: Vec<f32> = (0..len).map(|i| (i as f32 * 0.07).sin()).collect();
            let mut whole = Sound::default();
            whole.push(&bank, &samples, true);
            assert_eq!(whole.mel.len(), (len / HOP + 1) * N_MELS);

            for piece in [90, 1_600, 7_001] {
                let mut live = Sound::default();
                for more in samples.chunks(piece) {
                    live.push(&bank, more, false);
                }
                live.push(&bank, &[], true);
                assert!(live.mel == whole.mel, "{len} samples, {piece} at a time");
            }
        }
    }

    #[test]
    fn mel_floor_follows_the_loudest_sound_so_far() {
        let mut mel = vec![-10.0; N_MELS];
        mel.extend([0.0; N_MELS]);
        mel.extend([4.0; N_MELS]);
        let mut stream = Stream::default();
        // The loud third row has not been heard yet.
        assert_eq!(stream.scaled_mel(&mel, 0..2)[0], -1.0);
        assert_eq!(stream.scaled_mel(&mel, 0..3)[0], 0.0);
        // Going back over old rows keeps the level.
        assert_eq!(stream.scaled_mel(&mel, 0..1)[0], 0.0);
    }
}
