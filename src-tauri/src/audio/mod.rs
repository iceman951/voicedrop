pub mod resample;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use serde::Serialize;

use self::resample::{
    downmix_to_mono, encode_wav_16k_mono_pcm16, resample_to_16k, to_pcm16, LiveResampler,
    TARGET_SAMPLE_RATE,
};

#[derive(Debug, Clone, Serialize)]
pub struct AudioInputDevice {
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct RecordedAudio {
    pub wav_bytes: Vec<u8>,
    pub duration_ms: u64,
    pub native_sample_rate: u32,
    pub native_channels: u16,
}

/// Sample rate and channel count of the microphone.
type NativeFormat = (u32, u16);

/// Reads a recording that is still going on.
pub struct LiveAudio {
    buffer: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    /// Buffered samples read so far, over all channels.
    read: usize,
    resampler: LiveResampler,
}

impl LiveAudio {
    fn new(buffer: Arc<Mutex<Vec<f32>>>, (sample_rate, channels): NativeFormat) -> Self {
        Self {
            buffer,
            channels: channels.max(1) as usize,
            read: 0,
            resampler: LiveResampler::new(sample_rate),
        }
    }

    /// Returns the sound since the last call. The pieces together are the start of what the WAV
    /// of the finished recording holds.
    pub fn read_new(&mut self) -> Vec<f32> {
        let new = match self.buffer.lock() {
            Ok(buffer) => {
                let end = buffer.len() - buffer.len() % self.channels;
                buffer[self.read..end].to_vec()
            }
            Err(_) => return Vec::new(),
        };
        self.read += new.len();
        self.resampler
            .push(&downmix_to_mono(&new, self.channels))
            .into_iter()
            .map(|sample| f32::from(to_pcm16(sample)) / 32_768.0)
            .collect()
    }
}

/// Active microphone recording session running on a dedicated OS thread.
///
/// `cpal::Stream` is `!Send` on Windows (WASAPI) and macOS (CoreAudio), so the
/// stream is created, played, and dropped exclusively inside the worker thread.
pub struct ActiveRecording {
    stop_tx: Option<mpsc::Sender<()>>,
    result_rx: Option<mpsc::Receiver<Result<RecordedAudio>>>,
    worker: Option<JoinHandle<()>>,
    live_level_bits: Arc<AtomicU32>,
    buffer: Arc<Mutex<Vec<f32>>>,
    format: NativeFormat,
    started_at: Instant,
}

impl ActiveRecording {
    /// Spawns a dedicated audio capture thread and waits for the input stream
    /// to initialize cleanly before returning.
    pub fn start(preferred_device: Option<String>) -> Result<Self> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<NativeFormat>>(1);
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (result_tx, result_rx) = mpsc::channel::<Result<RecordedAudio>>();
        let live_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let level_clone = Arc::clone(&live_level_bits);
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let buffer_clone = Arc::clone(&buffer);

        let worker = thread::Builder::new()
            .name("voicedrop-audio-capture".to_string())
            .spawn(move || {
                capture_thread_main(
                    preferred_device,
                    level_clone,
                    buffer_clone,
                    ready_tx,
                    stop_rx,
                    result_tx,
                );
            })
            .context("Failed to spawn dedicated audio capture thread")?;

        match ready_rx.recv() {
            Ok(Ok(format)) => Ok(Self {
                stop_tx: Some(stop_tx),
                result_rx: Some(result_rx),
                worker: Some(worker),
                live_level_bits,
                buffer,
                format,
                started_at: Instant::now(),
            }),
            Ok(Err(err)) => {
                let _ = worker.join();
                Err(err)
            }
            Err(_) => {
                let _ = worker.join();
                Err(anyhow!("Audio capture thread exited unexpectedly during startup"))
            }
        }
    }

    /// Returns a normalized live microphone level in `[0.0, 1.0]` for HUD animation.
    pub fn current_level(&self) -> f32 {
        f32::from_bits(self.live_level_bits.load(Ordering::Relaxed))
    }

    /// Returns a reader for the sound recorded so far and from now on.
    pub fn live_audio(&self) -> LiveAudio {
        LiveAudio::new(Arc::clone(&self.buffer), self.format)
    }

    /// Returns elapsed recording duration in milliseconds.
    pub fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    /// Signals the audio thread to stop capturing, resamples the buffered audio
    /// to 16 kHz mono 16-bit PCM WAV in memory, and returns the result.
    pub fn stop(mut self) -> Result<RecordedAudio> {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }

        let res = match self.result_rx.take() {
            Some(rx) => rx
                .recv()
                .context("Audio capture thread closed before returning audio buffer")?,
            None => Err(anyhow!("Recording was already stopped")),
        };

        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }

        res
    }

    /// Cancels and discards the current recording cleanly.
    pub fn cancel(mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ActiveRecording {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Enumerates all available microphone input devices on the host OS.
pub fn list_input_devices() -> Result<Vec<AudioInputDevice>> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());

    let devices = host
        .input_devices()
        .context("Failed to enumerate audio input devices")?;

    let mut out = Vec::new();
    for device in devices {
        if let Ok(name) = device.name() {
            let is_default = default_name.as_deref() == Some(name.as_str());
            out.push(AudioInputDevice { name, is_default });
        }
    }

    out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

fn capture_thread_main(
    preferred_device: Option<String>,
    live_level_bits: Arc<AtomicU32>,
    buffer: Arc<Mutex<Vec<f32>>>,
    ready_tx: mpsc::SyncSender<Result<NativeFormat>>,
    stop_rx: mpsc::Receiver<()>,
    result_tx: mpsc::Sender<Result<RecordedAudio>>,
) {
    let host = cpal::default_host();

    let device = match resolve_input_device(&host, preferred_device.as_deref()) {
        Ok(dev) => dev,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let supported_config = match device.default_input_config() {
        Ok(cfg) => cfg,
        Err(err) => {
            let _ = ready_tx.send(Err(anyhow!(
                "Failed to query default input format for microphone: {err}"
            )));
            return;
        }
    };

    let sample_format = supported_config.sample_format();
    let native_sample_rate = supported_config.sample_rate().0;
    let native_channels = supported_config.channels();
    let stream_config: cpal::StreamConfig = supported_config.into();

    if let Ok(mut samples) = buffer.lock() {
        samples.reserve((native_sample_rate as usize) * (native_channels as usize) * 8);
    }

    let err_fn = |err| {
        tracing::error!("cpal input stream error: {err}");
    };

    let buf_cb = Arc::clone(&buffer);
    let level_cb = Arc::clone(&live_level_bits);

    let stream_result = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| {
                push_samples_and_update_rms(&buf_cb, &level_cb, data.iter().copied());
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                push_samples_and_update_rms(
                    &buf_cb,
                    &level_cb,
                    data.iter().map(|&s| (s as f32) / 32768.0),
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                push_samples_and_update_rms(
                    &buf_cb,
                    &level_cb,
                    data.iter().map(|&s| ((s as f32) - 32768.0) / 32768.0),
                );
            },
            err_fn,
            None,
        ),
        other => {
            let _ = ready_tx.send(Err(anyhow!(
                "Unsupported microphone sample format: {other:?}"
            )));
            return;
        }
    };

    let stream = match stream_result {
        Ok(s) => s,
        Err(err) => {
            let _ = ready_tx.send(Err(anyhow!("Failed to open microphone stream: {err}")));
            return;
        }
    };

    if let Err(err) = stream.play() {
        let _ = ready_tx.send(Err(anyhow!("Failed to start microphone stream: {err}")));
        return;
    }

    tracing::debug!(
        sample_rate = native_sample_rate,
        channels = native_channels,
        ?sample_format,
        "Audio capture stream started"
    );
    let _ = ready_tx.send(Ok((native_sample_rate, native_channels)));

    // Wait until stop signal arrives (or sender drops).
    let _ = stop_rx.recv();

    // Stop and release audio hardware immediately before resampling.
    drop(stream);
    live_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);

    let result = finalize_recorded_buffer(&buffer, native_sample_rate, native_channels);
    let _ = result_tx.send(result);
}

fn resolve_input_device(
    host: &cpal::Host,
    preferred_name: Option<&str>,
) -> Result<cpal::Device> {
    if let Some(target) = preferred_name.filter(|s| !s.trim().is_empty()) {
        if let Ok(devices) = host.input_devices() {
            for dev in devices {
                if dev.name().ok().as_deref() == Some(target) {
                    return Ok(dev);
                }
            }
        }
        tracing::warn!(
            device = target,
            "Configured microphone not found; falling back to system default"
        );
    }

    host.default_input_device()
        .ok_or_else(|| anyhow!("No microphone input device available on this system"))
}

fn push_samples_and_update_rms<I>(buffer: &Arc<Mutex<Vec<f32>>>, level_bits: &Arc<AtomicU32>, iter: I)
where
    I: ExactSizeIterator<Item = f32>,
{
    let count = iter.len();
    if count == 0 {
        return;
    }

    let mut sum_sq = 0.0_f32;
    if let Ok(mut guard) = buffer.lock() {
        guard.reserve(count);
        for sample in iter {
            sum_sq += sample * sample;
            guard.push(sample);
        }
    }

    let rms = (sum_sq / (count as f32)).sqrt();
    // Apply gentle perceptual boost so normal speech maps nicely into [0.0, 1.0].
    let scaled = (rms * 5.0).clamp(0.0, 1.0);
    let prev = f32::from_bits(level_bits.load(Ordering::Relaxed));
    let smoothed = prev * 0.45 + scaled * 0.55;
    level_bits.store(smoothed.to_bits(), Ordering::Relaxed);
}

fn finalize_recorded_buffer(
    buffer: &Arc<Mutex<Vec<f32>>>,
    native_sample_rate: u32,
    native_channels: u16,
) -> Result<RecordedAudio> {
    let interleaved = buffer
        .lock()
        .map_err(|_| anyhow!("Audio capture buffer mutex was poisoned"))?
        .clone();

    if interleaved.is_empty() {
        return Err(anyhow!("No audio samples were captured from microphone"));
    }

    let mono = downmix_to_mono(&interleaved, native_channels.max(1) as usize);
    let resampled_16k = resample_to_16k(&mono, native_sample_rate);
    let duration_ms = ((resampled_16k.len() as u64) * 1000) / (TARGET_SAMPLE_RATE as u64);
    let wav_bytes = encode_wav_16k_mono_pcm16(&resampled_16k)?;

    tracing::debug!(
        duration_ms,
        wav_bytes = wav_bytes.len(),
        native_sample_rate,
        native_channels,
        "Audio resampled to 16kHz mono PCM WAV"
    );

    Ok(RecordedAudio {
        wav_bytes,
        duration_ms,
        native_sample_rate,
        native_channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_audio_is_the_start_of_the_finished_wav() {
        for (rate, channels) in [(48_000, 2), (44_100, 1), (16_000, 1), (8_000, 1)] {
            let sound: Vec<f32> = (0..rate as usize * channels as usize)
                .map(|i| (i as f32 * 0.013).sin() * 1.1)
                .collect();
            let buffer = Arc::new(Mutex::new(Vec::new()));
            let mut live = LiveAudio::new(Arc::clone(&buffer), (rate, channels));
            let mut heard = Vec::new();
            for piece in sound.chunks(978) {
                buffer.lock().unwrap().extend_from_slice(piece);
                heard.extend(live.read_new());
            }

            let wav = finalize_recorded_buffer(&buffer, rate, channels).unwrap().wav_bytes;
            let finished: Vec<f32> = hound::WavReader::new(&wav[..])
                .unwrap()
                .samples::<i16>()
                .map(|s| f32::from(s.unwrap()) / 32_768.0)
                .collect();
            assert!(finished.len() - heard.len() < 32, "{rate} Hz lags too far behind");
            assert!(heard[..] == finished[..heard.len()], "{rate} Hz differs");
        }
    }
}
