use anyhow::{anyhow, Result};
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW};

#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongW, SetWindowLongW};

fn extract_hwnd(window: &WebviewWindow) -> Result<HWND> {
    let raw = window
        .hwnd()
        .map_err(|e| anyhow!("Failed to obtain Win32 HWND for pill window: {e}"))?;
    Ok(raw.0 as HWND)
}

/// Applies `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` and topmost ordering on Windows
/// so the Floating Pill never steals focus or appears in Alt+Tab / taskbar.
pub fn configure_non_activating_hud(window: &WebviewWindow) -> Result<()> {
    let hwnd = extract_hwnd(window)?;

    unsafe {
        #[cfg(target_pointer_width = "64")]
        {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let updated = ex_style | (WS_EX_NOACTIVATE as isize) | (WS_EX_TOOLWINDOW as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        }

        #[cfg(target_pointer_width = "32")]
        {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let updated = ex_style | (WS_EX_NOACTIVATE as i32) | (WS_EX_TOOLWINDOW as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, updated);
        }

        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }

    Ok(())
}

/// Shows the Floating Pill using `SW_SHOWNOACTIVATE` so the user's cursor stays
/// focused in whatever editor, browser, or chat app they are dictating into.
pub fn show_non_activating(window: &WebviewWindow) -> Result<()> {
    let hwnd = extract_hwnd(window)?;

    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    Ok(())
}

pub fn hide_window(window: &WebviewWindow) -> Result<()> {
    let hwnd = extract_hwnd(window)?;
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
    Ok(())
}
