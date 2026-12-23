//! Open-weight speech models running inside the app on ONNX Runtime (CPU).
//! No server, no API key, and audio never leaves the machine.

pub mod catalog;
pub mod download;
mod features;
mod openthai;
mod paxa;
mod rnnt;
mod tokenizer;
mod visai;

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use ort::environment::{Environment, EnvironmentBuilder};
use ort::session::Session;

use self::catalog::{EngineKind, LocalModel};
use super::Transcriber;

const SAMPLE_RATE: usize = 16_000;
/// Clips shorter than this (0.1 s) hold no speech and are too short for the feature extractors.
const MIN_SAMPLES: usize = SAMPLE_RATE / 10;

trait LocalEngine: Send {
    /// Longest piece of audio the model handles well in one pass.
    fn max_chunk_seconds(&self) -> f32;
    fn transcribe(&mut self, samples: &[f32], language: Option<&str>) -> Result<String>;
}

type Loaded = Option<(&'static str, Box<dyn LocalEngine>)>;

/// The loaded model stays in memory between dictations. Only one is kept, so switching frees the previous one.
static LOADED: Mutex<Loaded> = Mutex::new(None);

fn lock_loaded() -> MutexGuard<'static, Loaded> {
    // After a panic mid-inference the engine may be in an unknown state: drop it and reload.
    LOADED.lock().unwrap_or_else(|poisoned| {
        LOADED.clear_poison();
        let mut guard = poisoned.into_inner();
        *guard = None;
        guard
    })
}

#[derive(Clone)]
pub struct LocalTranscriber {
    model: &'static LocalModel,
    root: PathBuf,
}

impl LocalTranscriber {
    pub fn new(model_id: &str, root: PathBuf) -> Result<Self> {
        let model = catalog::find(model_id)
            .ok_or_else(|| anyhow!("Unknown on-device model '{model_id}'"))?;
        if !model.is_installed(&root) {
            return Err(anyhow!(
                "{} is not downloaded yet. Open Settings > Models to download it.",
                model.name
            ));
        }
        Ok(Self { model, root })
    }

    /// Loads the model ahead of time so that the first dictation does not wait for it. Blocking.
    pub fn preload(&self) -> Result<()> {
        self.with_engine(|_| Ok(()))
    }

    fn with_engine<T>(&self, run: impl FnOnce(&mut dyn LocalEngine) -> Result<T>) -> Result<T> {
        let mut loaded = lock_loaded();
        if loaded.as_ref().map(|(id, _)| *id) != Some(self.model.id) {
            *loaded = None;
            let started = std::time::Instant::now();
            let engine = load_engine(self.model, &self.model.dir(&self.root))
                .with_context(|| format!("Could not load {}", self.model.name))?;
            tracing::info!(
                model = self.model.id,
                load_ms = started.elapsed().as_millis() as u64,
                "Loaded on-device model"
            );
            *loaded = Some((self.model.id, engine));
        }
        let (_, engine) = loaded.as_mut().expect("engine was just loaded");
        run(engine.as_mut())
    }

    fn transcribe_samples(&self, samples: &[f32], language: Option<&str>) -> Result<String> {
        self.with_engine(|engine| {
            let max_chunk = (engine.max_chunk_seconds() * SAMPLE_RATE as f32) as usize;
            let mut texts = Vec::new();
            for chunk in split_at_pauses(samples, max_chunk) {
                if chunk.len() < MIN_SAMPLES {
                    continue;
                }
                let text = engine.transcribe(chunk, language)?;
                if !text.is_empty() {
                    texts.push(text);
                }
            }
            Ok(texts.join(" "))
        })
    }
}

#[async_trait]
impl Transcriber for LocalTranscriber {
    async fn transcribe(&self, wav_bytes: Vec<u8>, language: Option<&str>) -> Result<String> {
        let this = self.clone();
        let language = language.map(str::to_owned);
        tokio::task::spawn_blocking(move || {
            let samples = decode_wav(&wav_bytes)?;
            this.transcribe_samples(&samples, language.as_deref())
        })
        .await
        .context("On-device transcription crashed")?
    }
}

/// Frees a model from memory, e.g. before its files are deleted (Windows locks files that are in use).
fn unload(model_id: &str) {
    let mut loaded = lock_loaded();
    if loaded.as_ref().is_some_and(|(id, _)| *id == model_id) {
        *loaded = None;
    }
}

fn load_engine(model: &LocalModel, dir: &Path) -> Result<Box<dyn LocalEngine>> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    Ok(match model.engine {
        EngineKind::PoopeyAsr => Box::new(paxa::PoopeyAsr::load(dir, threads)?),
        EngineKind::Pruksa => Box::new(rnnt::Pruksa::load(dir, threads)?),
        EngineKind::Pathumma => Box::new(rnnt::Pathumma::load(dir, threads)?),
        EngineKind::OpenThaiEdge => Box::new(openthai::OpenThaiEdge::load(dir, threads)?),
        EngineKind::VisaiOpenSpeech => Box::new(visai::VisaiOpenSpeech::load(dir, threads)?),
    })
}

/// The process-wide ONNX Runtime environment that every session needs.
fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(env) = ENVIRONMENT.get() {
        return Ok(env);
    }
    let env = runtime()?
        .with_name("voicedrop")
        .with_telemetry(false)
        .build()
        .context("Failed to start ONNX Runtime")?;
    Ok(ENVIRONMENT.get_or_init(|| env))
}

#[cfg(not(target_os = "windows"))]
fn runtime() -> Result<EnvironmentBuilder> {
    Ok(ort::init())
}

/// Loads the `onnxruntime.dll` that ships next to the executable. The full path matters:
/// Windows has its own, older copy in System32.
#[cfg(target_os = "windows")]
fn runtime() -> Result<EnvironmentBuilder> {
    // Test executables live in a subfolder, so they use the build script's copy.
    let dir = if cfg!(test) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime")
    } else {
        let exe = std::env::current_exe().context("Failed to locate the executable")?;
        exe.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    let dll = dir.join("onnxruntime.dll");
    ort::init_from(&dll).with_context(|| {
        format!(
            "Failed to load {} (it needs the Microsoft Visual C++ Redistributable)",
            dll.display()
        )
    })
}

fn open_session(path: &Path, threads: usize) -> Result<Session> {
    let env = environment()?;
    let open = || -> ort::Result<Session> {
        Session::builder(env)?
            .with_intra_threads(threads)?
            // Idle workers must not burn CPU between dictations.
            .with_config_entry("session.intra_op.allow_spinning", "0")?
            .commit_from_file(path)
    };
    open().with_context(|| format!("Failed to open {}", path.display()))
}

fn argmax(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, v) in values.iter().enumerate() {
        if *v > values[best] {
            best = i;
        }
    }
    best
}

/// Reads the 16 kHz mono PCM16 WAV produced by the recording pipeline.
fn decode_wav(bytes: &[u8]) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).context("Invalid WAV audio")?;
    let spec = reader.spec();
    if spec.sample_rate as usize != SAMPLE_RATE || spec.channels != 1 || spec.bits_per_sample != 16
    {
        return Err(anyhow!("On-device models need 16 kHz mono 16-bit audio, got {spec:?}"));
    }
    reader
        .samples::<i16>()
        .map(|s| Ok(f32::from(s?) / 32_768.0))
        .collect()
}

/// Cuts audio into pieces of at most `max_len` samples. Each cut lands on the quietest
/// 200 ms within the last 40 % of the piece, which is where the speaker most likely paused.
fn split_at_pauses(samples: &[f32], max_len: usize) -> Vec<&[f32]> {
    const HOP: usize = SAMPLE_RATE / 100;
    const PAUSE_HOPS: usize = 20;

    let mut chunks = Vec::new();
    let mut rest = samples;
    while rest.len() > max_len {
        let search_from = max_len * 3 / 5;
        let energy: Vec<f32> = rest[search_from..max_len]
            .chunks_exact(HOP)
            .map(|hop| hop.iter().map(|x| x * x).sum())
            .collect();
        let quietest = energy
            .windows(PAUSE_HOPS)
            .map(|w| w.iter().sum::<f32>())
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(i, _)| i);
        let (head, tail) = rest.split_at(search_from + (quietest + PAUSE_HOPS / 2) * HOP);
        chunks.push(head);
        rest = tail;
    }
    chunks.push(rest);
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_long_audio_inside_the_pause() {
        let mut audio = vec![0.5f32; 50 * SAMPLE_RATE];
        audio[22 * SAMPLE_RATE..23 * SAMPLE_RATE].fill(0.0);
        let chunks = split_at_pauses(&audio, 28 * SAMPLE_RATE);
        assert_eq!(chunks.len(), 2);
        assert!((22 * SAMPLE_RATE..23 * SAMPLE_RATE).contains(&chunks[0].len()));
        assert_eq!(chunks.iter().map(|c| c.len()).sum::<usize>(), audio.len());
    }

    #[test]
    fn short_audio_stays_in_one_piece() {
        assert_eq!(split_at_pauses(&[0.0; 100], 1000).len(), 1);
    }

    #[test]
    fn reports_models_that_are_not_downloaded() {
        let err = LocalTranscriber::new(catalog::OPENTHAI_EDGE, PathBuf::from("does-not-exist"))
            .err()
            .expect("must fail");
        assert!(err.to_string().contains("not downloaded"));
        assert!(LocalTranscriber::new("nope", PathBuf::new()).is_err());
    }

    /// Runs the real models over a folder of WAV files and prints `model<TAB>file<TAB>text` lines:
    /// `VOICEDROP_MODELS=<models dir> VOICEDROP_WAVS=<dir> cargo test --release real_models -- --ignored --nocapture`
    #[test]
    #[ignore = "needs downloaded models and audio"]
    fn real_models() {
        let root = PathBuf::from(std::env::var("VOICEDROP_MODELS").expect("VOICEDROP_MODELS"));
        let wavs = std::env::var("VOICEDROP_WAVS").expect("VOICEDROP_WAVS");
        let mut files: Vec<PathBuf> = std::fs::read_dir(wavs)
            .expect("read wav dir")
            .map(|e| e.expect("dir entry").path())
            .filter(|p| p.extension().is_some_and(|e| e == "wav"))
            .collect();
        files.sort();
        for model in catalog::CATALOG {
            if !model.is_installed(&root) {
                println!("# {} is not downloaded, skipped", model.id);
                continue;
            }
            let transcriber = LocalTranscriber::new(model.id, root.clone()).expect("installed");
            let started = std::time::Instant::now();
            transcriber.preload().expect("load");
            println!("# {} loaded in {} ms", model.id, started.elapsed().as_millis());
            let started = std::time::Instant::now();
            let mut seconds = 0.0;
            for file in &files {
                let samples = decode_wav(&std::fs::read(file).expect("read")).expect("wav");
                seconds += samples.len() as f64 / SAMPLE_RATE as f64;
                let text = transcriber
                    .transcribe_samples(&samples, Some("th"))
                    .expect("transcribe");
                let name = file.file_stem().expect("file name").to_string_lossy();
                println!("{}\t{name}\t{text}", model.id);
            }
            let speed = seconds / started.elapsed().as_secs_f64();
            println!("# {} {speed:.1}x realtime", model.id);
        }
    }
}
