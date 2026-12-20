use anyhow::{anyhow, Result};
use objc2::runtime::{AnyObject, Bool};
use objc2::{msg_send, sel};
use tauri::WebviewWindow;

/// NSWindowCollectionBehavior flags:
/// - CanJoinAllSpaces (1 << 0): visible on every Mission Control space
/// - Stationary (1 << 4): unaffected by Exposé / Mission Control gestures
/// - IgnoresCycle (1 << 6): excluded from Cmd+` window cycling
/// - FullScreenAuxiliary (1 << 8): floats above fullscreen macOS apps
const COLLECTION_BEHAVIOR_HUD: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);

/// NSWindowStyleMaskNonactivatingPanel (1 << 7)
const NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL: usize = 1 << 7;

/// NSStatusWindowLevel (25) floats above standard windows and fullscreen apps.
const NS_STATUS_WINDOW_LEVEL: isize = 25;

/// Configures macOS `NSWindow` / `NSPanel` non-activating HUD attributes cleanly
/// on the AppKit main thread.
pub fn configure_non_activating_hud(window: &WebviewWindow) -> Result<()> {
    let win = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(raw_ptr) = win.ns_window() else {
                return;
            };
            let ns_window = raw_ptr as *mut AnyObject;
            if ns_window.is_null() {
                return;
            }

            unsafe {
                let _: () = msg_send![ns_window, setLevel: NS_STATUS_WINDOW_LEVEL];
                let _: () = msg_send![ns_window, setCollectionBehavior: COLLECTION_BEHAVIOR_HUD];
                let _: () = msg_send![ns_window, setHidesOnDeactivate: Bool::new(false)];
                let _: () = msg_send![ns_window, setCanHide: Bool::new(false)];
                let _: () = msg_send![ns_window, setIgnoresMouseEvents: Bool::new(true)];

                // Guard NSPanel-specific mask & selector so standard NSWindow instances never assert.
                let responds: Bool = msg_send![
                    ns_window,
                    respondsToSelector: sel!(setBecomesKeyOnlyIfNeeded:)
                ];
                if responds.as_bool() {
                    let current_mask: usize = msg_send![ns_window, styleMask];
                    let updated_mask = current_mask | NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL;
                    let _: () = msg_send![ns_window, setStyleMask: updated_mask];
                    let _: () = msg_send![ns_window, setBecomesKeyOnlyIfNeeded: Bool::new(true)];
                }
            }
        })
        .map_err(|e| anyhow!("Failed to schedule macOS HUD configuration on main thread: {e}"))
}

/// Displays the HUD using `orderFrontRegardless` (never `makeKeyAndOrderFront:`)
/// so the frontmost user application never loses keyboard focus.
pub fn show_non_activating(window: &WebviewWindow) -> Result<()> {
    let win = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(raw_ptr) = win.ns_window() else {
                return;
            };
            let ns_window = raw_ptr as *mut AnyObject;
            if ns_window.is_null() {
                return;
            }

            unsafe {
                let _: () = msg_send![ns_window, orderFrontRegardless];
            }
        })
        .map_err(|e| anyhow!("Failed to show macOS HUD without activation: {e}"))
}

/// Hides the HUD via `orderOut:nil`.
pub fn hide_window(window: &WebviewWindow) -> Result<()> {
    let win = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(raw_ptr) = win.ns_window() else {
                return;
            };
            let ns_window = raw_ptr as *mut AnyObject;
            if ns_window.is_null() {
                return;
            }

            unsafe {
                let nil: *const AnyObject = std::ptr::null();
                let _: () = msg_send![ns_window, orderOut: nil];
            }
        })
        .map_err(|e| anyhow!("Failed to hide macOS HUD: {e}"))
}
