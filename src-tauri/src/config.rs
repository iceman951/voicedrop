use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::transcriber::local::catalog;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelProvider {
    #[serde(rename = "openai_compat")]
    OpenAiCompat,
    /// Open-weight model running inside the app; `ModelProfile::model` is its catalog id.
    /// The alias keeps configs from before on-device models existed readable.
    #[serde(alias = "local_sidecar")]
    LocalOnnx,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DictationMode {
    Toggle,
    PushToTalk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    pub id: String,
    pub name: String,
    pub provider: ModelProvider,
    /// Optional direct hotkey slot (1..=9) bound to `<slot_modifier>+<slot>`.
    pub hotkey_slot: Option<u8>,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    /// ISO-639-1 language hint (e.g. `"th"`, `"en"`). `None` or `"auto"` auto-detects.
    pub language: Option<String>,
    /// Optional Whisper initial prompt (helpful for mixed Thai/English technical terms).
    pub prompt: Option<String>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    /// Global shortcut to trigger dictation (e.g. `"CommandOrControl+Shift+Space"`).
    pub dictation_shortcut: String,
    /// Dictation trigger behavior: Toggle-to-Record or Push-to-Talk.
    pub dictation_mode: DictationMode,
    /// Global shortcut to cycle to the next configured model profile.
    pub cycle_model_shortcut: String,
    /// Modifier prefix for direct model slot hotkeys `1..=9` (e.g. `"Ctrl+Alt"`).
    pub slot_modifier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    /// Selected microphone device name (`None` = system default input device).
    pub input_device: Option<String>,
    /// Minimum captured duration (ms) required before sending audio for transcription.
    #[serde(default = "default_min_duration_ms")]
    pub min_duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasteConfig {
    /// Delay (ms) after writing to clipboard and before simulating Ctrl+V / Cmd+V.
    #[serde(default = "default_pre_delay_ms")]
    pub pre_delay_ms: u64,
    /// Delay (ms) after simulating paste before restoring previous clipboard contents.
    #[serde(default = "default_restore_delay_ms")]
    pub restore_delay_ms: u64,
    /// Restore original clipboard content after pasting dictated text.
    #[serde(default = "default_true")]
    pub preserve_clipboard: bool,
    /// Append a trailing space after pasted text for continuous dictation.
    #[serde(default)]
    pub trailing_space: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudConfig {
    /// How long (ms) to keep the floating pill visible after switching models.
    #[serde(default = "default_model_switch_toast_ms")]
    pub model_switch_toast_ms: u64,
    /// How long (ms) to keep the floating pill visible after an error occurs.
    #[serde(default = "default_error_toast_ms")]
    pub error_toast_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_model_id: String,
    pub models: Vec<ModelProfile>,
    pub hotkeys: HotkeyConfig,
    #[serde(default)]
    pub audio: AudioConfig,
    #[serde(default)]
    pub paste: PasteConfig,
    #[serde(default)]
    pub hud: HudConfig,
}

const OPENTHAI_PROFILE_NAME: &str = "OpenThai ASR Edge (on-device)";

fn default_timeout_secs() -> u64 {
    30
}

fn default_min_duration_ms() -> u64 {
    250
}

fn default_pre_delay_ms() -> u64 {
    50
}

fn default_restore_delay_ms() -> u64 {
    120
}

fn default_true() -> bool {
    true
}

fn default_model_switch_toast_ms() -> u64 {
    1800
}

fn default_error_toast_ms() -> u64 {
    3200
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            min_duration_ms: default_min_duration_ms(),
        }
    }
}

impl Default for PasteConfig {
    fn default() -> Self {
        Self {
            pre_delay_ms: default_pre_delay_ms(),
            restore_delay_ms: default_restore_delay_ms(),
            preserve_clipboard: true,
            trailing_space: false,
        }
    }
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            model_switch_toast_ms: default_model_switch_toast_ms(),
            error_toast_ms: default_error_toast_ms(),
        }
    }
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            dictation_shortcut: "CommandOrControl+Shift+Space".to_string(),
            dictation_mode: DictationMode::Toggle,
            cycle_model_shortcut: "Ctrl+Alt+M".to_string(),
            slot_modifier: "Ctrl+Alt".to_string(),
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        let models = vec![
            ModelProfile {
                id: "paxa-poopeyasr-streaming".to_string(),
                name: "Paxa PoopeyASR (on-device)".to_string(),
                provider: ModelProvider::LocalOnnx,
                hotkey_slot: Some(1),
                base_url: String::new(),
                model: catalog::PAXA_POOPEYASR.to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
            ModelProfile {
                id: "pruksa-streaming".to_string(),
                name: "Genius-Tree Pruksa v3.0 (on-device)".to_string(),
                provider: ModelProvider::LocalOnnx,
                hotkey_slot: Some(2),
                base_url: String::new(),
                model: catalog::PRUKSA_STREAMING.to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
            ModelProfile {
                id: "pathumma-streaming".to_string(),
                name: "Pathumma ASR Streaming (on-device)".to_string(),
                provider: ModelProvider::LocalOnnx,
                hotkey_slot: Some(3),
                base_url: String::new(),
                model: catalog::PATHUMMA_STREAMING.to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
            ModelProfile {
                id: "groq-whisper-v3-turbo".to_string(),
                name: "Groq Whisper v3 Turbo".to_string(),
                provider: ModelProvider::OpenAiCompat,
                hotkey_slot: Some(4),
                base_url: "https://api.groq.com/openai/v1".to_string(),
                model: "whisper-large-v3-turbo".to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 30,
            },
            ModelProfile {
                id: "openai-gpt4o-mini-transcribe".to_string(),
                name: "OpenAI GPT-4o Mini Transcribe".to_string(),
                provider: ModelProvider::OpenAiCompat,
                hotkey_slot: Some(5),
                base_url: "https://api.openai.com/v1".to_string(),
                model: "gpt-4o-mini-transcribe".to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 30,
            },
            ModelProfile {
                id: "local-whisper-server".to_string(),
                name: "Local Whisper Server".to_string(),
                provider: ModelProvider::OpenAiCompat,
                hotkey_slot: Some(6),
                base_url: "http://127.0.0.1:8000/v1".to_string(),
                model: "Systran/faster-whisper-large-v3".to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
            ModelProfile {
                id: "openthai-asr-edge".to_string(),
                name: OPENTHAI_PROFILE_NAME.to_string(),
                provider: ModelProvider::LocalOnnx,
                hotkey_slot: Some(7),
                base_url: String::new(),
                model: catalog::OPENTHAI_EDGE.to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
            ModelProfile {
                id: "visai-openspeech".to_string(),
                name: "VISAI OpenSpeech (on-device)".to_string(),
                provider: ModelProvider::LocalOnnx,
                hotkey_slot: Some(8),
                base_url: String::new(),
                model: catalog::VISAI_OPENSPEECH.to_string(),
                api_key: None,
                language: None,
                prompt: None,
                timeout_secs: 60,
            },
        ];

        Self {
            active_model_id: models[0].id.clone(),
            models,
            hotkeys: HotkeyConfig::default(),
            audio: AudioConfig::default(),
            paste: PasteConfig::default(),
            hud: HudConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn active_model(&self) -> Option<&ModelProfile> {
        self.models
            .iter()
            .find(|m| m.id == self.active_model_id)
            .or_else(|| self.models.first())
    }

    pub fn model_by_slot(&self, slot: u8) -> Option<&ModelProfile> {
        self.models.iter().find(|m| m.hotkey_slot == Some(slot))
    }

    /// Ensures invariants hold after loading or editing config.
    pub fn normalize(&mut self) {
        if self.models.is_empty() {
            *self = Self::default();
            return;
        }

        // The old "Bundled whisper.cpp (Stub)" profile never worked. Turn it into a usable on-device one.
        for profile in &mut self.models {
            if profile.provider == ModelProvider::LocalOnnx
                && catalog::find(&profile.model).is_none()
            {
                profile.model = catalog::OPENTHAI_EDGE.to_string();
                if profile.name.contains("Stub") {
                    profile.name = OPENTHAI_PROFILE_NAME.to_string();
                }
            }
        }

        // Clamp hotkey slots to 1..=9 and remove duplicate slots (first wins).
        let mut used_slots = [false; 10];
        for profile in &mut self.models {
            if let Some(slot) = profile.hotkey_slot {
                if (1..=9).contains(&slot) && !used_slots[slot as usize] {
                    used_slots[slot as usize] = true;
                } else {
                    profile.hotkey_slot = None;
                }
            }
            if profile.timeout_secs == 0 {
                profile.timeout_secs = default_timeout_secs();
            }
        }

        if !self.models.iter().any(|m| m.id == self.active_model_id) {
            self.active_model_id = self.models[0].id.clone();
        }
    }
}

pub fn config_file_path(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .context("Failed to resolve Tauri app_config_dir")?;
    Ok(dir.join("config.json"))
}

pub fn load_config(app: &AppHandle) -> Result<AppConfig> {
    let path = config_file_path(app)?;
    if !path.exists() {
        let default_cfg = AppConfig::default();
        save_config(app, &default_cfg)?;
        return Ok(default_cfg);
    }

    let raw = fs::read_to_string(&path)
        .with_context(|| format!("Failed to read config file at {}", path.display()))?;
    let mut cfg: AppConfig = serde_json::from_str(&raw)
        .with_context(|| format!("Failed to parse JSON config at {}", path.display()))?;
    cfg.normalize();
    Ok(cfg)
}

pub fn save_config(app: &AppHandle, config: &AppConfig) -> Result<()> {
    let path = config_file_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!("Failed to create config directory at {}", parent.display())
        })?;
    }

    let json = serde_json::to_string_pretty(config)
        .context("Failed to serialize AppConfig to JSON")?;
    fs::write(&path, json)
        .with_context(|| format!("Failed to write config file at {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_sidecar_stub_profile_still_loads_and_becomes_usable() {
        let defaults = AppConfig::default();
        let stub = (defaults.models.iter())
            .position(|m| m.model == catalog::OPENTHAI_EDGE)
            .unwrap();
        let mut json = serde_json::to_value(defaults).unwrap();
        json["models"][0]["api_key"] = "keep-me".into();
        json["models"][stub]["provider"] = "local_sidecar".into();
        json["models"][stub]["model"] = "ggml-large-v3-turbo.bin".into();
        json["models"][stub]["name"] = "Bundled whisper.cpp (Stub)".into();

        let mut cfg: AppConfig = serde_json::from_value(json).unwrap();
        cfg.normalize();

        assert_eq!(cfg.models[0].api_key.as_deref(), Some("keep-me"));
        assert_eq!(cfg.models[stub].provider, ModelProvider::LocalOnnx);
        assert_eq!(cfg.models[stub].model, catalog::OPENTHAI_EDGE);
        assert_eq!(cfg.models[stub].name, OPENTHAI_PROFILE_NAME);
        let saved = serde_json::to_value(&cfg).unwrap();
        assert_eq!(saved["models"][stub]["provider"], "local_onnx");
    }

    #[test]
    fn a_new_installation_starts_with_poopeyasr() {
        let mut cfg = AppConfig::default();
        let slots: Vec<_> = cfg.models.iter().map(|m| m.hotkey_slot).collect();
        cfg.normalize();

        let active = cfg.active_model().unwrap();
        assert_eq!(active.provider, ModelProvider::LocalOnnx);
        assert_eq!(active.model, catalog::PAXA_POOPEYASR);
        assert_eq!(active.hotkey_slot, Some(1));
        // Every default model keeps its own hotkey.
        assert!(slots.iter().all(Option::is_some));
        assert_eq!(slots, cfg.models.iter().map(|m| m.hotkey_slot).collect::<Vec<_>>());
    }
}
