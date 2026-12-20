use std::collections::HashMap;
use std::str::FromStr;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::config::{AppConfig, DictationMode};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Dictate,
    CycleModel,
    SelectSlot(u8),
}

#[derive(Default)]
pub struct HotkeyRegistry {
    bindings: HashMap<u32, HotkeyAction>,
}

impl HotkeyRegistry {
    pub fn clear(&mut self) {
        self.bindings.clear();
    }

    pub fn insert(&mut self, shortcut_id: u32, action: HotkeyAction) {
        self.bindings.insert(shortcut_id, action);
    }

    pub fn resolve(&self, shortcut_id: u32) -> Option<HotkeyAction> {
        self.bindings.get(&shortcut_id).copied()
    }
}

/// Unregisters all previously registered global shortcuts and registers the
/// current dictation, cycle-model, and direct slot (`1..=9`) shortcuts.
///
/// Returns a list of human-readable warnings if any shortcut string is invalid
/// or already claimed by another desktop application.
pub fn sync_shortcuts(app: &AppHandle, config: &AppConfig) -> Vec<String> {
    let mut warnings = Vec::new();
    let manager = app.global_shortcut();

    if let Err(err) = manager.unregister_all() {
        tracing::warn!("Failed to unregister existing global shortcuts: {err}");
    }

    let state = app.state::<AppState>();
    let mut registry = state
        .hotkey_registry()
        .lock()
        .expect("hotkey registry mutex poisoned");
    registry.clear();

    // 1. Primary Dictation Hotkey
    register_one(
        app,
        &mut registry,
        &config.hotkeys.dictation_shortcut,
        HotkeyAction::Dictate,
        "Dictation",
        &mut warnings,
    );

    // 2. Cycle-Model Hotkey
    register_one(
        app,
        &mut registry,
        &config.hotkeys.cycle_model_shortcut,
        HotkeyAction::CycleModel,
        "Cycle Model",
        &mut warnings,
    );

    // 3. Direct Model Slot Hotkeys (e.g. Ctrl+Alt+1 .. Ctrl+Alt+9)
    let modifier = config.hotkeys.slot_modifier.trim();
    if !modifier.is_empty() {
        for profile in &config.models {
            if let Some(slot) = profile.hotkey_slot {
                if (1..=9).contains(&slot) {
                    let combo = format!("{modifier}+{slot}");
                    let label = format!("Model Slot #{slot} ({})", profile.name);
                    register_one(
                        app,
                        &mut registry,
                        &combo,
                        HotkeyAction::SelectSlot(slot),
                        &label,
                        &mut warnings,
                    );
                }
            }
        }
    }

    warnings
}

fn register_one(
    app: &AppHandle,
    registry: &mut HotkeyRegistry,
    accelerator: &str,
    action: HotkeyAction,
    label: &str,
    warnings: &mut Vec<String>,
) {
    let trimmed = accelerator.trim();
    if trimmed.is_empty() {
        return;
    }

    let shortcut = match Shortcut::from_str(trimmed) {
        Ok(sc) => sc,
        Err(err) => {
            let msg = format!("{label}: invalid shortcut '{trimmed}' ({err})");
            tracing::warn!("{msg}");
            warnings.push(msg);
            return;
        }
    };

    let shortcut_id = shortcut.id();
    match app.global_shortcut().register(shortcut) {
        Ok(()) => {
            tracing::info!(shortcut = trimmed, ?action, "Registered global shortcut");
            registry.insert(shortcut_id, action);
        }
        Err(err) => {
            let msg = format!("{label}: could not register '{trimmed}' ({err})");
            tracing::warn!("{msg}");
            warnings.push(msg);
        }
    }
}

/// Global callback registered on `tauri_plugin_global_shortcut::Builder`.
pub fn handle_shortcut_event(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    let state = app.state::<AppState>();

    let action = {
        let registry = state
            .hotkey_registry()
            .lock()
            .expect("hotkey registry mutex poisoned");
        registry.resolve(shortcut.id())
    };

    let Some(action) = action else {
        return;
    };

    match action {
        HotkeyAction::Dictate => {
            let mode = state.config_snapshot().hotkeys.dictation_mode;
            match (mode, event.state()) {
                (DictationMode::Toggle, ShortcutState::Pressed) => {
                    state.toggle_recording(app);
                }
                (DictationMode::PushToTalk, ShortcutState::Pressed) => {
                    state.start_recording(app);
                }
                (DictationMode::PushToTalk, ShortcutState::Released) => {
                    state.stop_and_transcribe(app);
                }
                (DictationMode::Toggle, ShortcutState::Released) => {}
            }
        }
        HotkeyAction::CycleModel => {
            if event.state() == ShortcutState::Pressed {
                state.cycle_model(app);
            }
        }
        HotkeyAction::SelectSlot(slot) => {
            if event.state() == ShortcutState::Pressed {
                state.select_model_by_slot(app, slot);
            }
        }
    }
}
