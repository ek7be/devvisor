//! Shared native-notification helper.
//!
//! The Tauri notification plugin is registered in `lib.rs` and permitted by
//! `capabilities/default.json`, so the same call reaches the OS notification
//! centre on macOS, Linux and Windows. Both auto cleanup and the break
//! reminders go through here so permission handling and error logging live in
//! one place.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;
use tauri_plugin_notification::{NotificationExt, PermissionState};

static PERMISSION_CHECKED: AtomicBool = AtomicBool::new(false);

/// Ask the plugin once whether notifications are available. Desktop builds
/// report `Granted` (the OS runs its own approval flow on first display), but
/// any plugin error is surfaced in the log rather than silently dropped.
fn ensure_permission(app: &AppHandle) -> bool {
    if !PERMISSION_CHECKED.swap(true, Ordering::SeqCst) {
        match app.notification().request_permission() {
            Ok(PermissionState::Granted) => {}
            Ok(state) => {
                eprintln!("Notifications are not permitted ({state:?}); skipping notification");
                return false;
            }
            Err(error) => {
                eprintln!("Could not check notification permission: {error}");
                return false;
            }
        }
    }
    true
}

/// Show a notification, logging (rather than propagating) plugin failures.
/// A failed notification must never interrupt cleanup or the reminder worker.
/// Returns whether the notification was actually shown, so callers can attach
/// a sound only to delivered notifications.
pub fn show_notification(app: &AppHandle, title: &str, body: impl Into<String>) -> bool {
    if !ensure_permission(app) {
        return false;
    }
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => true,
        Err(error) => {
            eprintln!("Could not show notification '{title}': {error}");
            false
        }
    }
}
