import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppConfig,
  AudioInputDevice,
  HistoryEntry,
  HudPayload,
  LocalModelProgress,
  LocalModelStatus,
  ModelProfile,
  SaveConfigResult,
} from "./types";

export const EVENT_HUD_STATE = "voicedrop://hud-state";
export const EVENT_CONFIG_UPDATED = "voicedrop://config-updated";
export const EVENT_HISTORY_UPDATED = "voicedrop://history-updated";
export const EVENT_LOCAL_MODEL_PROGRESS = "voicedrop://local-model-progress";
export const EVENT_LOCAL_MODELS_CHANGED = "voicedrop://local-models-changed";

export function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export function saveConfig(config: AppConfig): Promise<SaveConfigResult> {
  return invoke<SaveConfigResult>("save_config", { config });
}

export function setActiveModel(modelId: string, showToast = true): Promise<void> {
  return invoke<void>("set_active_model", {
    modelId,
    showToast,
  });
}

export function cycleModel(): Promise<void> {
  return invoke<void>("cycle_model");
}

export function toggleRecording(): Promise<void> {
  return invoke<void>("toggle_recording");
}

export function getHudState(): Promise<HudPayload> {
  return invoke<HudPayload>("get_hud_state");
}

export function previewPill(): Promise<void> {
  return invoke<void>("preview_pill");
}

export function listAudioDevices(): Promise<AudioInputDevice[]> {
  return invoke<AudioInputDevice[]>("list_audio_devices");
}

export function getHistory(): Promise<HistoryEntry[]> {
  return invoke<HistoryEntry[]>("get_history");
}

export function clearHistory(): Promise<void> {
  return invoke<void>("clear_history");
}

export function copyToClipboard(text: string): Promise<void> {
  return invoke<void>("copy_to_clipboard", { text });
}

export function getConfigPath(): Promise<string> {
  return invoke<string>("get_config_path");
}

export function testModelConnection(profile: ModelProfile): Promise<string> {
  return invoke<string>("test_model_connection", { profile });
}

export function listLocalModels(): Promise<LocalModelStatus[]> {
  return invoke<LocalModelStatus[]>("list_local_models");
}

/** Resolves when the model is downloaded and verified. */
export function downloadLocalModel(modelId: string): Promise<void> {
  return invoke<void>("download_local_model", { modelId });
}

export function cancelLocalModelDownload(modelId: string): Promise<void> {
  return invoke<void>("cancel_local_model_download", { modelId });
}

export function deleteLocalModel(modelId: string): Promise<void> {
  return invoke<void>("delete_local_model", { modelId });
}

export function onLocalModelProgress(
  handler: (progress: LocalModelProgress) => void,
): Promise<UnlistenFn> {
  return listen<LocalModelProgress>(EVENT_LOCAL_MODEL_PROGRESS, (event) => handler(event.payload));
}

export function onLocalModelsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen(EVENT_LOCAL_MODELS_CHANGED, () => handler());
}

export function onHudStateChanged(
  handler: (payload: HudPayload) => void,
): Promise<UnlistenFn> {
  return listen<HudPayload>(EVENT_HUD_STATE, (event) => handler(event.payload));
}

export function onConfigUpdated(
  handler: (config: AppConfig) => void,
): Promise<UnlistenFn> {
  return listen<AppConfig>(EVENT_CONFIG_UPDATED, (event) => handler(event.payload));
}

export function onHistoryUpdated(
  handler: (entries: HistoryEntry[]) => void,
): Promise<UnlistenFn> {
  return listen<HistoryEntry[]>(EVENT_HISTORY_UPDATED, (event) => handler(event.payload));
}
