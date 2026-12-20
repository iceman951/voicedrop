use anyhow::{Context, Result};
use tauri::{PhysicalPosition, WebviewWindow};

#[cfg(target_os = "windows")]
use super::windows as platform;

#[cfg(target_os = "macos")]
use super::macos as platform;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use super::fallback as platform;

/// Applies OS-level non-focus-stealing HUD styles and places the Floating Pill
/// near the top-center of the primary monitor.
pub fn configure_pill_window(window: &WebviewWindow) -> Result<()> {
    // Allow clicks to pass through so accidental pointer interaction never steals focus.
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    let _ = window.set_skip_taskbar(true);

    platform::configure_non_activating_hud(window)?;
    position_pill_top_center(window)?;
    Ok(())
}

/// Displays the Floating Pill HUD without stealing focus from the user's active window.
pub fn show_pill_no_activate(window: &WebviewWindow) -> Result<()> {
    let _ = position_pill_top_center(window);
    platform::show_non_activating(window)
}

/// Hides the Floating Pill HUD without disturbing window focus.
pub fn hide_pill(window: &WebviewWindow) -> Result<()> {
    platform::hide_window(window)
}

/// Centers the Floating Pill horizontally near the top of the primary monitor.
pub fn position_pill_top_center(window: &WebviewWindow) -> Result<()> {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());

    if let Some(monitor) = monitor {
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let scale = monitor.scale_factor();
        let win_size = window
            .outer_size()
            .context("Failed to query pill window outer_size")?;

        let x = mon_pos.x + ((mon_size.width as i32 - win_size.width as i32) / 2);
        let top_margin = (28.0 * scale).round() as i32;
        let y = mon_pos.y + top_margin;

        window
            .set_position(PhysicalPosition::new(x, y))
            .context("Failed to position pill window")?;
    }

    Ok(())
}
