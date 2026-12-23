//! Transcribes a recording while the user is still speaking.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::audio::LiveAudio;
use crate::transcriber::local::LiveTranscription;

/// How often new sound goes to the model.
const INTERVAL: Duration = Duration::from_millis(100);

/// Runs on its own thread, which ends when this is stopped or dropped.
pub struct LiveCaptions {
    model_id: String,
    stop_tx: mpsc::Sender<()>,
    worker: JoinHandle<Option<LiveTranscription>>,
}

impl LiveCaptions {
    /// Calls `on_text` with the whole text so far every time it changes.
    pub fn start(
        model_id: String,
        mut transcription: LiveTranscription,
        mut audio: LiveAudio,
        on_text: impl Fn(&str) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (stop_tx, stop_rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("voicedrop-live-captions".to_string())
            .spawn(move || {
                let mut shown = String::new();
                loop {
                    match transcription.hear(&audio.read_new()) {
                        Ok(text) if text != shown => {
                            on_text(&text);
                            shown = text;
                        }
                        Ok(_) => {}
                        Err(err) => {
                            tracing::warn!("Live transcription stopped: {err:#}");
                            return None;
                        }
                    }
                    if stop_rx.recv_timeout(INTERVAL) != Err(RecvTimeoutError::Timeout) {
                        return Some(transcription);
                    }
                }
            })?;
        Ok(Self {
            model_id,
            stop_tx,
            worker,
        })
    }

    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    /// Ends the captions and returns the final text, or `None` if the recording has to be
    /// transcribed from the start. `wav_bytes` is the whole recording. Blocking.
    pub fn finish(self, wav_bytes: &[u8]) -> Option<String> {
        let _ = self.stop_tx.send(());
        let transcription = self.worker.join().ok().flatten()?;
        match transcription.finish(wav_bytes) {
            Ok(text) => Some(text),
            Err(err) => {
                tracing::warn!("Live transcription could not be finished: {err:#}");
                None
            }
        }
    }
}
