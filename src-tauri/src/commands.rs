use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::audio::{self, AudioInputDevice};
use crate::config::{self, AppConfig, ModelProfile, ModelProvider};
use crate::os;
use crate::state::{AppState, HistoryEntry, HudPayload};
use crate::transcriber::local::download::{self, LocalModelStatus};
use crate::transcriber::local::{catalog, LocalTranscriber};
use crate::transcriber::openai_compat::OpenAiCompatTranscriber;

const EVENT_LOCAL_MODEL_PROGRESS: &str = "voicedrop://local-model-progress";
const EVENT_LOCAL_MODELS_CHANGED: &str = "voicedrop://local-models-changed";

#[derive(Debug, Serialize)]
pub struct SaveConfigResult {
    pub config: AppConfig,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config_snapshot()
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<SaveConfigResult, String> {
    let warnings = state
        .save_and_apply_config(&app, config)
        .map_err(|e| format!("{e:#}"))?;
    Ok(SaveConfigResult {
        config: state.config_snapshot(),
        warnings,
    })
}

#[tauri::command]
pub fn set_active_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
    show_toast: Option<bool>,
) -> Result<(), String> {
    state
        .set_active_model(&app, &model_id, show_toast.unwrap_or(true))
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn cycle_model(app: AppHandle, state: State<'_, AppState>) {
    state.cycle_model(&app);
}

#[tauri::command]
pub fn toggle_recording(app: AppHandle, state: State<'_, AppState>) {
    state.toggle_recording(&app);
}

#[tauri::command]
pub fn get_hud_state(state: State<'_, AppState>) -> HudPayload {
    state.hud_snapshot()
}

#[tauri::command]
pub fn preview_pill(app: AppHandle, state: State<'_, AppState>) {
    state.preview_pill(&app);
}

#[tauri::command]
pub fn list_audio_devices() -> Result<Vec<AudioInputDevice>, String> {
    audio::list_input_devices().map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Vec<HistoryEntry> {
    state.history_snapshot()
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, AppState>) {
    state.clear_history(&app);
}

#[tauri::command]
pub fn copy_to_clipboard(text: String) -> Result<(), String> {
    os::paste::copy_text(&text).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn get_config_path(app: AppHandle) -> Result<String, String> {
    config::config_file_path(&app)
        .map(|p| p.display().to_string())
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn test_model_connection(
    app: AppHandle,
    profile: ModelProfile,
) -> Result<String, String> {
    match profile.provider {
        ModelProvider::OpenAiCompat => {
            let client =
                OpenAiCompatTranscriber::from_profile(&profile).map_err(|e| format!("{e:#}"))?;
            client
                .test_connection()
                .await
                .map_err(|e| format!("{e:#}"))
        }
        ModelProvider::LocalOnnx => {
            let root = catalog::models_root(&app).map_err(|e| format!("{e:#}"))?;
            let model =
                LocalTranscriber::new(&profile.model, root).map_err(|e| format!("{e:#}"))?;
            tauri::async_runtime::spawn_blocking(move || model.preload())
                .await
                .map_err(|e| format!("Model loading crashed: {e}"))?
                .map_err(|e| format!("{e:#}"))?;
            Ok("Model loaded and ready".to_string())
        }
    }
}

fn find_local_model(model_id: &str) -> Result<&'static catalog::LocalModel, String> {
    catalog::find(model_id).ok_or_else(|| format!("Unknown on-device model '{model_id}'"))
}

#[tauri::command]
pub fn list_local_models(app: AppHandle) -> Result<Vec<LocalModelStatus>, String> {
    let root = catalog::models_root(&app).map_err(|e| format!("{e:#}"))?;
    Ok(download::statuses(&root))
}

/// Resolves once the model is downloaded and verified. Progress is sent as events meanwhile.
#[tauri::command]
pub async fn download_local_model(app: AppHandle, model_id: String) -> Result<(), String> {
    let model = find_local_model(&model_id)?;
    let root = catalog::models_root(&app).map_err(|e| format!("{e:#}"))?;
    let result = download::download(model, &root, |progress| {
        let _ = app.emit(EVENT_LOCAL_MODEL_PROGRESS, progress);
    })
    .await;
    let _ = app.emit(EVENT_LOCAL_MODELS_CHANGED, ());
    result.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn cancel_local_model_download(model_id: String) {
    download::cancel(&model_id);
}

#[tauri::command]
pub async fn delete_local_model(app: AppHandle, model_id: String) -> Result<(), String> {
    let model = find_local_model(&model_id)?;
    let root = catalog::models_root(&app).map_err(|e| format!("{e:#}"))?;
    // Waits for a running transcription to finish, so keep it off the async threads.
    let result = tauri::async_runtime::spawn_blocking(move || download::delete(model, &root))
        .await
        .map_err(|e| format!("Deleting crashed: {e}"))?;
    let _ = app.emit(EVENT_LOCAL_MODELS_CHANGED, ());
    result.map_err(|e| format!("{e:#}"))
}
