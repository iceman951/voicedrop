use anyhow::{Context, Result};
use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::icon;
use crate::state::{AppState, HudStatus};

pub const TRAY_ID: &str = "voicedrop-tray";

const MENU_TOGGLE_DICTATION: &str = "toggle_dictation";
const MENU_OPEN_SETTINGS: &str = "open_settings";
const MENU_QUIT: &str = "quit";
const MENU_MODEL_PREFIX: &str = "model:";

pub fn init_tray(app: &AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    let status = state.current_status();
    let menu = build_tray_menu(app)?;
    let icon = render_tray_icon(status);

    let show_menu_on_left = cfg!(target_os = "macos");

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("VoiceDrop — Speech-to-Text Dictation")
        .menu(&menu)
        .show_menu_on_left_click(show_menu_on_left)
        .on_menu_event(|app_handle, event| {
            let id = event.id().as_ref();
            match id {
                MENU_TOGGLE_DICTATION => {
                    app_handle.state::<AppState>().toggle_recording(app_handle);
                }
                MENU_OPEN_SETTINGS => {
                    open_settings_window(app_handle);
                }
                MENU_QUIT => {
                    app_handle.exit(0);
                }
                other if other.starts_with(MENU_MODEL_PREFIX) => {
                    let model_id = &other[MENU_MODEL_PREFIX.len()..];
                    let _ = app_handle
                        .state::<AppState>()
                        .set_active_model(app_handle, model_id, true);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if !cfg!(target_os = "macos") {
                    open_settings_window(tray.app_handle());
                }
            }
        })
        .build(app)
        .context("Failed to initialize system tray icon")?;

    Ok(())
}

/// Rebuilds the dynamic tray menu and updates the tray icon to reflect
/// the current active model and dictation state.
pub fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    let state = app.state::<AppState>();
    let status = state.current_status();
    let cfg = state.config_snapshot();
    let active_name = cfg
        .active_model()
        .map(|m| m.name.as_str())
        .unwrap_or("No Model");

    let status_label = match status {
        HudStatus::Idle => "Idle",
        HudStatus::Recording => "Recording",
        HudStatus::Transcribing => "Transcribing",
        HudStatus::Error => "Error",
    };

    let _ = tray.set_tooltip(Some(format!("VoiceDrop — {active_name} ({status_label})")));
    let _ = tray.set_icon(Some(render_tray_icon(status)));

    if let Ok(menu) = build_tray_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
}

/// Shows and focuses the Settings window from the tray.
pub fn open_settings_window(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }

    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn build_tray_menu(app: &AppHandle) -> Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let cfg = state.config_snapshot();
    let status = state.current_status();

    let active_name = cfg
        .active_model()
        .map(|m| m.name.clone())
        .unwrap_or_else(|| "None".to_string());

    let status_word = match status {
        HudStatus::Idle => "Idle",
        HudStatus::Recording => "Recording...",
        HudStatus::Transcribing => "Transcribing...",
        HudStatus::Error => "Error",
    };

    let status_item = MenuItemBuilder::with_id("status", format!("{active_name}  •  {status_word}"))
        .enabled(false)
        .build(app)?;

    let toggle_label = match status {
        HudStatus::Recording => "Stop & Transcribe",
        HudStatus::Transcribing => "Transcribing...",
        _ => "Start Dictation",
    };
    let toggle_item = MenuItemBuilder::with_id(MENU_TOGGLE_DICTATION, toggle_label)
        .enabled(status != HudStatus::Transcribing)
        .build(app)?;

    // Build dynamic Switch Model submenu
    let mut model_submenu_builder = SubmenuBuilder::new(app, "Switch Model");
    for profile in &cfg.models {
        let slot_prefix = match profile.hotkey_slot {
            Some(s) => format!("[#{s}] "),
            None => String::new(),
        };
        let label = format!("{slot_prefix}{}", profile.name);
        let item_id = format!("{MENU_MODEL_PREFIX}{}", profile.id);
        let check_item = CheckMenuItemBuilder::with_id(item_id, label)
            .checked(profile.id == cfg.active_model_id)
            .build(app)?;
        model_submenu_builder = model_submenu_builder.item(&check_item);
    }
    let model_submenu = model_submenu_builder.build()?;

    let settings_item = MenuItemBuilder::with_id(MENU_OPEN_SETTINGS, "Settings...").build(app)?;
    let quit_item = MenuItemBuilder::with_id(MENU_QUIT, "Quit VoiceDrop").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .separator()
        .item(&toggle_item)
        .item(&model_submenu)
        .separator()
        .item(&settings_item)
        .item(&quit_item)
        .build()?;

    Ok(menu)
}

/// The logo in black and white. It inverts while recording, dims while transcribing, and only an
/// error adds a color.
fn render_tray_icon(status: HudStatus) -> Image<'static> {
    const SIZE: u32 = 32;
    let (plate, drop) = match status {
        HudStatus::Idle => (icon::BLACK, icon::WHITE),
        HudStatus::Recording => (icon::WHITE, icon::BLACK),
        HudStatus::Transcribing => (icon::BLACK, [0x8c, 0x8c, 0x8c]),
        HudStatus::Error => (icon::BLACK, [0xff, 0x5a, 0x4f]),
    };
    Image::new_owned(icon::render(SIZE, plate, drop), SIZE, SIZE)
}
