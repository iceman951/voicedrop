pub mod audio;
pub mod captions;
pub mod commands;
pub mod config;
pub mod hotkeys;
pub mod icon;
pub mod os;
pub mod state;
pub mod transcriber;
pub mod tray;

use tauri::{Manager, RunEvent, WindowEvent};
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();

    let app = tauri::Builder::default()
        // Must be the first plugin. Two copies would fight over the hotkeys, so starting VoiceDrop
        // again only opens the settings of the one that is running.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::open_settings_window(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(hotkeys::handle_shortcut_event)
                .build(),
        )
        .setup(|app| {
            // Keep tray-first behavior on macOS (no Dock icon while settings is hidden).
            #[cfg(target_os = "macos")]
            {
                let _ = app
                    .handle()
                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            if let Some(pill_window) = app.get_webview_window("pill") {
                if let Err(err) = os::window::configure_pill_window(&pill_window) {
                    tracing::warn!("Could not configure non-activating HUD pill: {err:#}");
                }
            }

            tray::init_tray(app.handle())?;

            let cfg = app.state::<AppState>().config_snapshot();
            let warnings = hotkeys::sync_shortcuts(app.handle(), &cfg);
            for warn in warnings {
                tracing::warn!("Startup shortcut warning: {warn}");
            }

            tracing::info!("VoiceDrop initialized in tray-first mode");
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the Settings window hides it back to the System Tray instead of quitting.
            if window.label() == "settings" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    #[cfg(target_os = "macos")]
                    {
                        let _ = window
                            .app_handle()
                            .set_activation_policy(tauri::ActivationPolicy::Accessory);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::set_active_model,
            commands::cycle_model,
            commands::toggle_recording,
            commands::get_hud_state,
            commands::preview_pill,
            commands::list_audio_devices,
            commands::get_history,
            commands::clear_history,
            commands::copy_to_clipboard,
            commands::get_config_path,
            commands::test_model_connection,
            commands::list_local_models,
            commands::download_local_model,
            commands::cancel_local_model_download,
            commands::delete_local_model,
        ])
        .build(tauri::generate_context!())
        .expect("error while building VoiceDrop");

    // Must happen before `run`: Tauri creates the configured windows before calling the `setup`
    // hook, so their pages can already invoke commands that need this state.
    let first_run = config::config_file_path(app.handle()).is_ok_and(|path| !path.exists());
    let loaded_cfg = match config::load_config(app.handle()) {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!("Failed to load config.json, using defaults: {err:#}");
            config::AppConfig::default()
        }
    };
    app.manage(AppState::new(loaded_cfg));

    app.run(move |app, event| {
        // The default model has to be downloaded first, so a new user needs to see where.
        if first_run && matches!(event, RunEvent::Ready) {
            tray::open_settings_window(app);
        }
    });
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("voicedrop_lib=info,warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}
