//! OS registration for "Launch at login".
//!
//! The platform specifics (launchd on macOS, the Run key on Windows, an XDG
//! autostart entry on Linux) belong to the autostart plugin. Keeping every call
//! behind this module means commands and the builder never depend on the
//! plugin's API directly, and the saved boolean remains the single source of
//! truth for the preference shown in Settings.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// True when the OS entry differs from the persisted preference.
pub fn needs_apply(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let current = app
        .autolaunch()
        .is_enabled()
        .map_err(|error| format!("Could not read launch-at-login state: {error}"))?;
    Ok(current != enabled)
}

/// Write the preference to the OS. A failure is surfaced to the caller so a
/// rejected registration is never persisted as if it had succeeded.
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        app.autolaunch()
            .enable()
            .map_err(|error| format!("Could not enable launch at login: {error}"))
    } else {
        app.autolaunch()
            .disable()
            .map_err(|error| format!("Could not disable launch at login: {error}"))
    }
}

/// Called after settings load on every start. Reconciles the OS entry with the
/// saved flag, including repairs when the login item was removed by hand.
pub fn reconcile(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if needs_apply(app, enabled)? {
        apply(app, enabled)?;
    }
    Ok(())
}
