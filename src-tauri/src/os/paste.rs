use std::borrow::Cow;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use arboard::{Clipboard, ImageData};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

use crate::config::PasteConfig;

enum SavedClipboard {
    Text(String),
    Image(ImageData<'static>),
    Empty,
}

/// Injects Unicode / Thai-safe text at the user's currently focused cursor:
///
/// 1. Back up current clipboard content (text or image) when `preserve_clipboard` is enabled.
/// 2. Write transcribed UTF-8 text to the OS clipboard via `arboard`.
/// 3. Sleep `pre_delay_ms` (default `50ms`) so the clipboard settles.
/// 4. Simulate layout-independent `Ctrl+V` (Windows) or `Cmd+V` (macOS) via `enigo`
///    using virtual key codes (`VK_V` / `kVK_ANSI_V`) so Thai/non-Latin keyboard
///    layouts paste reliably.
/// 5. Sleep `restore_delay_ms` (default `120ms`) so the target app completes reading the paste.
/// 6. Restore previous clipboard contents.
pub fn paste_text_at_cursor(text: &str, cfg: &PasteConfig) -> Result<()> {
    let mut final_text = text.to_string();
    if cfg.trailing_space && !final_text.is_empty() && !final_text.ends_with(' ') {
        final_text.push(' ');
    }

    let mut clipboard = Clipboard::new().context("Failed to access system clipboard")?;

    let saved = if cfg.preserve_clipboard {
        snapshot_clipboard(&mut clipboard)
    } else {
        SavedClipboard::Empty
    };

    clipboard
        .set_text(final_text)
        .context("Failed to place transcribed text into clipboard")?;

    // Release clipboard handle briefly on Windows before target app reads it.
    drop(clipboard);

    if cfg.pre_delay_ms > 0 {
        thread::sleep(Duration::from_millis(cfg.pre_delay_ms));
    }

    let paste_res = simulate_paste_shortcut();

    if cfg.restore_delay_ms > 0 {
        thread::sleep(Duration::from_millis(cfg.restore_delay_ms));
    }

    if cfg.preserve_clipboard {
        if let Ok(mut cb) = Clipboard::new() {
            restore_clipboard(&mut cb, saved);
        }
    }

    paste_res
}

/// Writes text directly to the system clipboard (used by History copy button).
pub fn copy_text(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new().context("Failed to access system clipboard")?;
    clipboard
        .set_text(text.to_string())
        .context("Failed to copy text to clipboard")
}

fn snapshot_clipboard(clipboard: &mut Clipboard) -> SavedClipboard {
    if let Ok(text) = clipboard.get_text() {
        return SavedClipboard::Text(text);
    }
    if let Ok(img) = clipboard.get_image() {
        return SavedClipboard::Image(ImageData {
            width: img.width,
            height: img.height,
            bytes: Cow::Owned(img.bytes.into_owned()),
        });
    }
    SavedClipboard::Empty
}

fn restore_clipboard(clipboard: &mut Clipboard, saved: SavedClipboard) {
    match saved {
        SavedClipboard::Text(text) => {
            if let Err(err) = clipboard.set_text(text) {
                tracing::warn!("Failed to restore previous clipboard text: {err}");
            }
        }
        SavedClipboard::Image(img) => {
            if let Err(err) = clipboard.set_image(img) {
                tracing::warn!("Failed to restore previous clipboard image: {err}");
            }
        }
        SavedClipboard::Empty => {}
    }
}

#[cfg(target_os = "windows")]
fn simulate_paste_shortcut() -> Result<()> {
    const VK_V: u32 = 0x56;

    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|e| anyhow!("Failed to initialize keyboard simulator (enigo): {e}"))?;

    enigo
        .key(Key::Control, Direction::Press)
        .map_err(|e| anyhow!("Failed to press Control key: {e}"))?;
    thread::sleep(Duration::from_millis(15));

    // Using virtual key VK_V ensures Ctrl+V works even when the active Windows
    // keyboard layout is Thai (Kedmanee / Pattachote) or another non-Latin layout.
    let click_res = enigo
        .key(Key::Other(VK_V), Direction::Click)
        .map_err(|e| anyhow!("Failed to send V key for Ctrl+V paste: {e}"));

    thread::sleep(Duration::from_millis(15));
    let release_res = enigo
        .key(Key::Control, Direction::Release)
        .map_err(|e| anyhow!("Failed to release Control key: {e}"));

    click_res?;
    release_res?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn simulate_paste_shortcut() -> Result<()> {
    // macOS Carbon/CoreGraphics virtual key code for physical ANSI 'V' key.
    const K_VK_ANSI_V: u32 = 0x09;

    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| {
        anyhow!(
            "Failed to initialize keyboard simulator on macOS ({e}). \
             Grant Accessibility permission in System Settings > Privacy & Security > Accessibility."
        )
    })?;

    enigo
        .key(Key::Meta, Direction::Press)
        .map_err(|e| anyhow!("Failed to press Command key: {e}"))?;
    thread::sleep(Duration::from_millis(15));

    // Using kVK_ANSI_V ensures Cmd+V works regardless of active Thai/English input source.
    let click_res = enigo
        .key(Key::Other(K_VK_ANSI_V), Direction::Click)
        .map_err(|e| anyhow!("Failed to send V key for Cmd+V paste: {e}"));

    thread::sleep(Duration::from_millis(15));
    let release_res = enigo
        .key(Key::Meta, Direction::Release)
        .map_err(|e| anyhow!("Failed to release Command key: {e}"));

    click_res?;
    release_res?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn simulate_paste_shortcut() -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|e| anyhow!("Failed to initialize keyboard simulator (enigo): {e}"))?;

    enigo
        .key(Key::Control, Direction::Press)
        .map_err(|e| anyhow!("Failed to press Control key: {e}"))?;
    thread::sleep(Duration::from_millis(15));
    let click_res = enigo
        .key(Key::Unicode('v'), Direction::Click)
        .map_err(|e| anyhow!("Failed to send Ctrl+V: {e}"));
    thread::sleep(Duration::from_millis(15));
    let release_res = enigo
        .key(Key::Control, Direction::Release)
        .map_err(|e| anyhow!("Failed to release Control key: {e}"));

    click_res?;
    release_res?;
    Ok(())
}
