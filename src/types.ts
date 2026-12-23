export type ModelProvider = "openai_compat" | "local_onnx";

export type DictationMode = "toggle" | "push_to_talk";

export type HudStatus = "idle" | "recording" | "transcribing" | "error";

export interface ModelProfile {
  id: string;
  name: string;
  provider: ModelProvider;
  hotkey_slot: number | null;
  base_url: string;
  model: string;
  api_key: string | null;
  language: string | null;
  prompt: string | null;
  timeout_secs: number;
}

export interface HotkeyConfig {
  dictation_shortcut: string;
  dictation_mode: DictationMode;
  cycle_model_shortcut: string;
  slot_modifier: string;
}

export interface AudioConfig {
  input_device: string | null;
  min_duration_ms: number;
}

export interface PasteConfig {
  pre_delay_ms: number;
  restore_delay_ms: number;
  preserve_clipboard: boolean;
  trailing_space: boolean;
}

export interface HudConfig {
  model_switch_toast_ms: number;
  error_toast_ms: number;
}

export interface AppConfig {
  active_model_id: string;
  models: ModelProfile[];
  hotkeys: HotkeyConfig;
  audio: AudioConfig;
  paste: PasteConfig;
  hud: HudConfig;
}

export interface HudPayload {
  status: HudStatus;
  model_id: string;
  model_name: string;
  hotkey_slot: number | null;
  message: string | null;
  audio_level: number;
  elapsed_ms: number;
  /** The end of what was understood so far, if the model transcribes while recording. */
  live_text: string;
}

export interface HistoryEntry {
  id: string;
  timestamp: string;
  model_name: string;
  text: string;
  duration_ms: number;
  latency_ms: number;
}

export interface AudioInputDevice {
  name: string;
  is_default: boolean;
}

/** An open-weight model that can run on this computer. `id` is what `ModelProfile.model` refers to. */
export interface LocalModelStatus {
  id: string;
  name: string;
  description: string;
  languages: string[];
  credit: string;
  license: string;
  homepage: string;
  total_bytes: number;
  installed: boolean;
  downloading: boolean;
}

export interface LocalModelProgress {
  id: string;
  downloaded_bytes: number;
  total_bytes: number;
}

export interface SaveConfigResult {
  config: AppConfig;
  warnings: string[];
}
