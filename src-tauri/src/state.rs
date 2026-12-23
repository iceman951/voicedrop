use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

use crate::audio::{ActiveRecording, LiveAudio};
use crate::captions::LiveCaptions;
use crate::config::{self, AppConfig, ModelProfile, ModelProvider};
use crate::hotkeys::{self, HotkeyRegistry};
use crate::os;
use crate::transcriber::{self, local};
use crate::tray;

pub const EVENT_HUD_STATE: &str = "voicedrop://hud-state";
pub const EVENT_CONFIG_UPDATED: &str = "voicedrop://config-updated";
pub const EVENT_HISTORY_UPDATED: &str = "voicedrop://history-updated";

const MAX_HISTORY_ENTRIES: usize = 30;
/// The HUD has room for less than this; it shows the end of longer texts.
const MAX_LIVE_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HudStatus {
    Idle,
    Recording,
    Transcribing,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct HudPayload {
    pub status: HudStatus,
    pub model_id: String,
    pub model_name: String,
    pub hotkey_slot: Option<u8>,
    pub message: Option<String>,
    pub audio_level: f32,
    pub elapsed_ms: u64,
    /// The end of what was understood so far, if the model transcribes while recording.
    pub live_text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub model_name: String,
    pub text: String,
    pub duration_ms: u64,
    pub latency_ms: u64,
}

struct RuntimeState {
    status: HudStatus,
    message: Option<String>,
    recording: Option<ActiveRecording>,
    captions: Option<LiveCaptions>,
    live_text: String,
    hud_hide_generation: u64,
    history: VecDeque<HistoryEntry>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            status: HudStatus::Idle,
            message: None,
            recording: None,
            captions: None,
            live_text: String::new(),
            hud_hide_generation: 0,
            history: VecDeque::with_capacity(MAX_HISTORY_ENTRIES),
        }
    }
}

pub struct AppState {
    config: Mutex<AppConfig>,
    runtime: Mutex<RuntimeState>,
    hotkeys: Mutex<HotkeyRegistry>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Mutex::new(config),
            runtime: Mutex::new(RuntimeState::default()),
            hotkeys: Mutex::new(HotkeyRegistry::default()),
        }
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config
            .lock()
            .expect("config mutex poisoned")
            .clone()
    }

    pub fn hotkey_registry(&self) -> &Mutex<HotkeyRegistry> {
        &self.hotkeys
    }

    pub fn hud_snapshot(&self) -> HudPayload {
        let cfg = self.config_snapshot();
        let active = cfg.active_model();
        let (model_id, model_name, hotkey_slot) = match active {
            Some(m) => (m.id.clone(), m.name.clone(), m.hotkey_slot),
            None => (String::new(), "No Model".to_string(), None),
        };

        let rt = self.runtime.lock().expect("runtime mutex poisoned");
        let (audio_level, elapsed_ms) = match &rt.recording {
            Some(rec) => (rec.current_level(), rec.elapsed_ms()),
            None => (0.0, 0),
        };

        HudPayload {
            status: rt.status,
            model_id,
            model_name,
            hotkey_slot,
            message: rt.message.clone(),
            audio_level,
            elapsed_ms,
            live_text: rt.live_text.clone(),
        }
    }

    pub fn current_status(&self) -> HudStatus {
        self.runtime
            .lock()
            .expect("runtime mutex poisoned")
            .status
    }

    pub fn history_snapshot(&self) -> Vec<HistoryEntry> {
        self.runtime
            .lock()
            .expect("runtime mutex poisoned")
            .history
            .iter()
            .cloned()
            .collect()
    }

    pub fn clear_history(&self, app: &AppHandle) {
        {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            rt.history.clear();
        }
        let _ = app.emit(EVENT_HISTORY_UPDATED, Vec::<HistoryEntry>::new());
    }

    /// Saves updated config to disk, re-registers global shortcuts, and syncs tray & frontend.
    /// Returns a list of any non-fatal shortcut registration warnings.
    pub fn save_and_apply_config(
        &self,
        app: &AppHandle,
        mut new_cfg: AppConfig,
    ) -> Result<Vec<String>> {
        new_cfg.normalize();
        config::save_config(app, &new_cfg)?;

        {
            let mut guard = self.config.lock().expect("config mutex poisoned");
            *guard = new_cfg.clone();
        }

        let warnings = hotkeys::sync_shortcuts(app, &new_cfg);
        tray::refresh_tray(app);
        let _ = app.emit(EVENT_CONFIG_UPDATED, &new_cfg);
        self.emit_hud(app);
        Ok(warnings)
    }

    /// Switches the active STT model profile and optionally flashes the Floating Pill HUD.
    pub fn set_active_model(
        &self,
        app: &AppHandle,
        model_id: &str,
        show_toast: bool,
    ) -> Result<()> {
        let (updated_cfg, toast_ms, switched_name) = {
            let mut cfg = self.config.lock().expect("config mutex poisoned");
            let found = cfg
                .models
                .iter()
                .find(|m| m.id == model_id)
                .ok_or_else(|| anyhow!("Model profile '{model_id}' not found"))?;
            let name = found.name.clone();
            cfg.active_model_id = model_id.to_string();
            config::save_config(app, &cfg)?;
            (cfg.clone(), cfg.hud.model_switch_toast_ms, name)
        };

        let is_idle_or_error = {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            if rt.status == HudStatus::Idle || rt.status == HudStatus::Error {
                rt.status = HudStatus::Idle;
                rt.message = Some("Active model".to_string());
                true
            } else {
                false
            }
        };

        tracing::info!(model = %switched_name, "Switched active STT model");
        tray::refresh_tray(app);
        let _ = app.emit(EVENT_CONFIG_UPDATED, &updated_cfg);
        self.emit_hud(app);

        if show_toast && is_idle_or_error {
            self.show_pill_with_auto_hide(app, toast_ms);
        }

        Ok(())
    }

    pub fn select_model_by_slot(&self, app: &AppHandle, slot: u8) {
        let model_id = {
            let cfg = self.config.lock().expect("config mutex poisoned");
            cfg.model_by_slot(slot).map(|m| m.id.clone())
        };

        if let Some(id) = model_id {
            if let Err(err) = self.set_active_model(app, &id, true) {
                self.show_error(app, format!("Failed to switch model: {err}"));
            }
        }
    }

    pub fn cycle_model(&self, app: &AppHandle) {
        let next_id = {
            let cfg = self.config.lock().expect("config mutex poisoned");
            if cfg.models.is_empty() {
                None
            } else {
                let idx = cfg
                    .models
                    .iter()
                    .position(|m| m.id == cfg.active_model_id)
                    .unwrap_or(0);
                let next_idx = (idx + 1) % cfg.models.len();
                Some(cfg.models[next_idx].id.clone())
            }
        };

        if let Some(id) = next_id {
            if let Err(err) = self.set_active_model(app, &id, true) {
                self.show_error(app, format!("Failed to cycle model: {err}"));
            }
        }
    }

    pub fn toggle_recording(&self, app: &AppHandle) {
        let status = self.current_status();
        match status {
            HudStatus::Idle | HudStatus::Error => self.start_recording(app),
            HudStatus::Recording => self.stop_and_transcribe(app),
            HudStatus::Transcribing => {
                tracing::debug!("Ignoring toggle while transcription is in progress");
            }
        }
    }

    pub fn start_recording(&self, app: &AppHandle) {
        let (preferred_device, local_model, can_start) = {
            let cfg = self.config.lock().expect("config mutex poisoned");
            let rt = self.runtime.lock().expect("runtime mutex poisoned");
            let ok = rt.status == HudStatus::Idle || rt.status == HudStatus::Error;
            let local_model = cfg
                .active_model()
                .filter(|m| m.provider == ModelProvider::LocalOnnx)
                .map(|m| m.model.clone());
            (cfg.audio.input_device.clone(), local_model, ok)
        };

        if !can_start {
            return;
        }

        match ActiveRecording::start(preferred_device) {
            Ok(recording) => {
                let live_audio = recording.live_audio();
                {
                    let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
                    rt.status = HudStatus::Recording;
                    rt.message = Some("Listening...".to_string());
                    rt.recording = Some(recording);
                    rt.captions = None;
                    rt.live_text.clear();
                    rt.hud_hide_generation = rt.hud_hide_generation.wrapping_add(1);
                }

                self.show_pill_persistent(app);
                tray::refresh_tray(app);
                self.emit_hud(app);
                self.spawn_audio_level_emitter(app.clone());
                if let Some(model_id) = local_model {
                    self.start_local_model(app, model_id, live_audio);
                }
            }
            Err(err) => {
                tracing::error!("Microphone start failed: {err:#}");
                self.show_error(app, format!("Mic error: {err}"));
            }
        }
    }

    /// Gets an on-device model going while the user is still speaking: it shows its text live if
    /// it can, and is only loaded otherwise. Failures are only logged here: transcription runs
    /// into the same problem and reports it on the HUD.
    fn start_local_model(&self, app: &AppHandle, model_id: String, audio: LiveAudio) {
        let transcriber = match local::catalog::models_root(app)
            .and_then(|root| local::LocalTranscriber::new(&model_id, root))
        {
            Ok(transcriber) => transcriber,
            Err(err) => {
                tracing::warn!("Cannot preload on-device model: {err:#}");
                return;
            }
        };
        let Some(transcription) = transcriber.live() else {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(err) = transcriber.preload() {
                    tracing::warn!("Cannot preload on-device model: {err:#}");
                }
            });
            return;
        };

        // The audio level emitter sends the text to the HUD.
        let app = app.clone();
        let show = move |text: &str| {
            let state = app.state::<AppState>();
            let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
            if rt.status == HudStatus::Recording {
                rt.live_text = last_chars(text, MAX_LIVE_CHARS).to_string();
            }
        };
        match LiveCaptions::start(model_id, transcription, audio, show) {
            Ok(captions) => {
                let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
                if rt.status == HudStatus::Recording {
                    rt.captions = Some(captions);
                }
            }
            Err(err) => tracing::warn!("Cannot start live transcription: {err}"),
        }
    }

    pub fn stop_and_transcribe(&self, app: &AppHandle) {
        let (recording, captions, profile, cfg) = {
            let cfg = self.config.lock().expect("config mutex poisoned").clone();
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            if rt.status != HudStatus::Recording {
                return;
            }

            let Some(rec) = rt.recording.take() else {
                rt.status = HudStatus::Idle;
                return;
            };
            let captions = rt.captions.take();

            let Some(active_profile) = cfg.active_model().cloned() else {
                rec.cancel();
                rt.status = HudStatus::Error;
                rt.message = Some("No STT model configured".to_string());
                return;
            };

            rt.status = HudStatus::Transcribing;
            rt.message = Some("Transcribing...".to_string());
            rt.hud_hide_generation = rt.hud_hide_generation.wrapping_add(1);

            (rec, captions, active_profile, cfg)
        };

        self.show_pill_persistent(app);
        tray::refresh_tray(app);
        self.emit_hud(app);

        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            run_transcription_pipeline(app_handle, recording, captions, profile, cfg).await;
        });
    }

    pub fn preview_pill(&self, app: &AppHandle) {
        let toast_ms = self.config_snapshot().hud.model_switch_toast_ms;
        {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            if rt.status == HudStatus::Idle {
                rt.message = Some("Ready to dictate".to_string());
            }
        }
        self.emit_hud(app);
        self.show_pill_with_auto_hide(app, toast_ms);
    }

    fn show_error(&self, app: &AppHandle, err_msg: String) {
        let error_toast_ms = self.config_snapshot().hud.error_toast_ms;
        {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            rt.status = HudStatus::Error;
            rt.message = Some(err_msg);
            rt.live_text.clear();
        }
        tray::refresh_tray(app);
        self.emit_hud(app);
        self.show_pill_with_auto_hide(app, error_toast_ms);
    }

    fn finish_idle(&self, app: &AppHandle, brief_message: Option<String>, hide_after_ms: u64) {
        {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            rt.status = HudStatus::Idle;
            rt.message = brief_message;
            rt.live_text.clear();
        }
        tray::refresh_tray(app);
        self.emit_hud(app);
        if hide_after_ms == 0 {
            self.hide_pill_now(app);
        } else {
            self.show_pill_with_auto_hide(app, hide_after_ms);
        }
    }

    fn push_history(&self, app: &AppHandle, entry: HistoryEntry) {
        let snapshot = {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            rt.history.push_front(entry);
            while rt.history.len() > MAX_HISTORY_ENTRIES {
                rt.history.pop_back();
            }
            rt.history.iter().cloned().collect::<Vec<_>>()
        };
        let _ = app.emit(EVENT_HISTORY_UPDATED, snapshot);
    }

    fn emit_hud(&self, app: &AppHandle) {
        let payload = self.hud_snapshot();
        let _ = app.emit(EVENT_HUD_STATE, &payload);
    }

    fn show_pill_persistent(&self, app: &AppHandle) {
        if let Some(pill) = app.get_webview_window("pill") {
            if let Err(err) = os::window::show_pill_no_activate(&pill) {
                tracing::warn!("Failed to show floating pill HUD: {err}");
            }
        }
    }

    fn hide_pill_now(&self, app: &AppHandle) {
        if let Some(pill) = app.get_webview_window("pill") {
            let _ = os::window::hide_pill(&pill);
        }
    }

    fn show_pill_with_auto_hide(&self, app: &AppHandle, delay_ms: u64) {
        let generation = {
            let mut rt = self.runtime.lock().expect("runtime mutex poisoned");
            rt.hud_hide_generation = rt.hud_hide_generation.wrapping_add(1);
            rt.hud_hide_generation
        };

        self.show_pill_persistent(app);

        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            let state = app_handle.state::<AppState>();
            let should_hide = {
                let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
                if rt.hud_hide_generation == generation
                    && rt.status != HudStatus::Recording
                    && rt.status != HudStatus::Transcribing
                {
                    if rt.status == HudStatus::Error {
                        rt.status = HudStatus::Idle;
                    }
                    rt.message = None;
                    true
                } else {
                    false
                }
            };

            if should_hide {
                state.hide_pill_now(&app_handle);
                tray::refresh_tray(&app_handle);
                state.emit_hud(&app_handle);
            }
        });
    }

    fn spawn_audio_level_emitter(&self, app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(65));
            loop {
                interval.tick().await;
                let state = app.state::<AppState>();
                if state.current_status() != HudStatus::Recording {
                    break;
                }
                state.emit_hud(&app);
            }
        });
    }
}

fn timestamp_now() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}

fn last_chars(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().nth(count.saturating_sub(1));
    &text[start.map_or(0, |(i, _)| i)..]
}

async fn run_transcription_pipeline(
    app: AppHandle,
    recording: ActiveRecording,
    captions: Option<LiveCaptions>,
    profile: ModelProfile,
    cfg: AppConfig,
) {
    let state = app.state::<AppState>();

    // Stop cpal stream & resample to 16 kHz mono WAV off the async runtime thread.
    let recorded = match tokio::task::spawn_blocking(move || recording.stop()).await {
        Ok(Ok(audio)) => audio,
        Ok(Err(err)) => {
            tracing::error!("Audio finalization failed: {err:#}");
            state.show_error(&app, format!("Audio error: {err}"));
            return;
        }
        Err(err) => {
            state.show_error(&app, format!("Audio thread panicked: {err}"));
            return;
        }
    };

    if recorded.duration_ms < cfg.audio.min_duration_ms {
        tracing::debug!(
            duration_ms = recorded.duration_ms,
            min_ms = cfg.audio.min_duration_ms,
            "Ignoring ultra-short recording"
        );
        state.finish_idle(&app, None, 0);
        return;
    }

    let adapter = match local::catalog::models_root(&app)
        .and_then(|root| transcriber::create_transcriber(&profile, &root))
    {
        Ok(t) => t,
        Err(err) => {
            state.show_error(&app, format!("{err}"));
            return;
        }
    };

    let t0 = Instant::now();
    // Most of the work is done already if the model listened along, unless the user has switched
    // to another model since.
    let captions = captions.filter(|c| {
        profile.provider == ModelProvider::LocalOnnx && c.model_id() == profile.model
    });
    let live_transcript = match captions {
        Some(captions) => {
            let wav_bytes = recorded.wav_bytes.clone();
            tokio::task::spawn_blocking(move || captions.finish(&wav_bytes))
                .await
                .ok()
                .flatten()
        }
        None => None,
    };
    let result = match live_transcript {
        Some(text) => Ok(text),
        None => {
            adapter
                .transcribe(recorded.wav_bytes, profile.language.as_deref())
                .await
        }
    };
    let transcript = match result {
        Ok(text) => text,
        Err(err) => {
            tracing::error!(model = %profile.name, "Transcription failed: {err:#}");
            state.show_error(&app, format!("{err}"));
            return;
        }
    };
    let latency_ms = t0.elapsed().as_millis() as u64;

    if transcript.trim().is_empty() {
        tracing::info!("STT returned empty transcript");
        state.finish_idle(&app, Some("No speech detected".to_string()), 1100);
        return;
    }

    let paste_text = transcript.clone();
    let paste_cfg = cfg.paste.clone();
    let paste_result = tokio::task::spawn_blocking(move || {
        os::paste::paste_text_at_cursor(&paste_text, &paste_cfg)
    })
    .await;

    match paste_result {
        Ok(Ok(())) => {
            tracing::info!(
                model = %profile.name,
                chars = transcript.chars().count(),
                latency_ms,
                "Transcribed and pasted at cursor"
            );

            state.push_history(
                &app,
                HistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    timestamp: timestamp_now(),
                    model_name: profile.name.clone(),
                    text: transcript,
                    duration_ms: recorded.duration_ms,
                    latency_ms,
                },
            );

            state.finish_idle(&app, Some("Pasted".to_string()), 750);
        }
        Ok(Err(err)) => {
            tracing::error!("Paste injection failed: {err:#}");
            // Still preserve transcript in history so user never loses dictated text.
            state.push_history(
                &app,
                HistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    timestamp: timestamp_now(),
                    model_name: profile.name.clone(),
                    text: transcript,
                    duration_ms: recorded.duration_ms,
                    latency_ms,
                },
            );
            state.show_error(&app, format!("Paste failed: {err}"));
        }
        Err(err) => {
            state.show_error(&app, format!("Paste task error: {err}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_chars_keeps_the_end_of_long_text() {
        assert_eq!(last_chars("สวัสดี", 3), "สดี");
        assert_eq!(last_chars("สวัสดี", 6), "สวัสดี");
        assert_eq!(last_chars("สวัสดี", 50), "สวัสดี");
        assert_eq!(last_chars("", 5), "");
    }
}
