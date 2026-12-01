//! macOS activation policy follows the wide-window surface.
//!
//! Devvisor launches as an `Accessory` app so it has no Dock tile and is absent
//! from ⌘-Tab. The wide window is a real app window: while it is the active
//! surface Devvisor becomes `Regular`, which adds both the Dock tile and the
//! ⌘-Tab entry. Collapsing or closing it returns to `Accessory`. macOS exposes
//! no policy that separates the two, so they always move together.

use tauri::{AppHandle, Manager};

/// Last policy we asked macOS for. `u8::MAX` means "not set yet": the startup
/// call must go through even though its desired state is also `Accessory`.
#[cfg(target_os = "macos")]
const UNSET: u8 = u8::MAX;
#[cfg(target_os = "macos")]
const ACCESSORY: u8 = 0;
#[cfg(target_os = "macos")]
const REGULAR: u8 = 1;

#[cfg(target_os = "macos")]
static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(UNSET);

/// Apply the menu-bar-only policy synchronously during setup, before the run
/// loop starts, so a cold launch never flashes a Dock tile. `sync` then takes
/// over for every later surface change.
#[cfg(target_os = "macos")]
pub fn install(app: &mut tauri::App<tauri::Wry>) {
    use std::sync::atomic::Ordering;

    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    CURRENT.store(ACCESSORY, Ordering::SeqCst);
}

/// No policy to apply on other desktops.
#[cfg(not(target_os = "macos"))]
pub fn install(_app: &mut tauri::App<tauri::Wry>) {}

/// Align the app's activation policy with whether the wide window is open.
/// Repeated calls with the same state are ignored: bouncing the policy is what
/// makes macOS leave stale Dock icons behind.
#[cfg(target_os = "macos")]
pub fn sync(app: &AppHandle, wide_window_open: bool) {
    use std::sync::atomic::Ordering;

    let desired = if wide_window_open { REGULAR } else { ACCESSORY };
    if CURRENT.load(Ordering::SeqCst) == desired {
        return;
    }
    let policy = if wide_window_open {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    };
    // The setter is delivered to the main run loop; a failure must not stop a
    // surface change, so keep the last-known state unchanged on error and let
    // the next transition retry.
    if let Err(error) = app.set_activation_policy(policy) {
        eprintln!("Could not set activation policy: {error}");
        return;
    }
    CURRENT.store(desired, Ordering::SeqCst);
}

/// On other desktops the tray and taskbar rules are platform-native; there is
/// no activation policy to toggle.
#[cfg(not(target_os = "macos"))]
pub fn sync(_app: &AppHandle, _wide_window_open: bool) {}

/// Make the native close button drop the app out of ⌘-Tab as well. Attached
/// once at setup, where the window declared in `tauri.conf.json` already
/// exists. `sync` is idempotent, so a close event after an explicit collapse
/// is harmless.
pub fn watch_wide_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("detached") else {
        return;
    };
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed => {
            sync(&handle, false);
        }
        _ => {}
    });
}
