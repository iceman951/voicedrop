use anyhow::{anyhow, Result};
use tauri::WebviewWindow;

pub fn configure_non_activating_hud(_window: &WebviewWindow) -> Result<()> {
    Ok(())
}

pub fn show_non_activating(window: &WebviewWindow) -> Result<()> {
    window
        .show()
        .map_err(|e| anyhow!("Failed to show pill window: {e}"))
}

pub fn hide_window(window: &WebviewWindow) -> Result<()> {
    window
        .hide()
        .map_err(|e| anyhow!("Failed to hide pill window: {e}"))
}
