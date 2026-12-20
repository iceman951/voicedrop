use anyhow::{Context, Result};
use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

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

/// Rebuilds the dynamic tray menu and updates the tray icon accent color to reflect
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

/// Renders a crisp 32x32 procedural RGBA tray icon reflecting current dictation status.
fn render_tray_icon(status: HudStatus) -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

    let (accent_r, accent_g, accent_b) = match status {
        HudStatus::Idle => (34u8, 211u8, 238u8),         // Cyan
        HudStatus::Recording => (244u8, 63u8, 94u8),     // Rose-Red
        HudStatus::Transcribing => (245u8, 158u8, 11u8), // Amber
        HudStatus::Error => (249u8, 115u8, 22u8),        // Orange
    };

    let s = SIZE as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dist_circle = (fx - cx).hypot(fy - cy) - (s * 0.44);
            if dist_circle > 1.0 {
                continue;
            }

            let alpha = (1.0 - dist_circle).clamp(0.0, 1.0);
            let nx = (fx - cx) / (s * 0.5);
            let ny = (fy - cy) / (s * 0.5);

            // Microphone capsule in center
            let cap_dx = nx.abs();
            let cap_dy = (ny + 0.14).abs() - 0.16;
            let cap_dist = cap_dx.hypot(cap_dy.max(0.0)) - 0.21;

            // Stand arc + stem
            let arc_r = nx.hypot(ny + 0.04);
            let in_arc = ny > -0.04 && (arc_r - 0.37).abs() < 0.075;
            let in_stem = nx.abs() < 0.075 && ny > 0.31 && ny < 0.56;
            let in_base = nx.abs() < 0.24 && (ny - 0.56).abs() < 0.07;

            let (r, g, b) = if cap_dist <= 0.0 {
                (accent_r, accent_g, accent_b)
            } else if in_arc || in_stem || in_base {
                (241u8, 245u8, 249u8)
            } else {
                (15u8, 23u8, 42u8)
            };

            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    Image::new_owned(rgba, SIZE, SIZE)
}
