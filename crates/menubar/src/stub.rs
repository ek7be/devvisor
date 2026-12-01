//! Non-macOS stub. The feature simply does not exist on Linux or Windows.

use super::{MenuBarApp, MenuBarStatus, WakeCallback};

/// Prepare any native resources. A no-op off macOS.
pub fn prepare() {}

pub fn status(_hidden_bundles: &[String]) -> MenuBarStatus {
    MenuBarStatus::unsupported()
}

pub fn list_apps() -> Vec<MenuBarApp> {
    Vec::new()
}

/// No menu-bar integration off macOS, so there is no own bundle id either.
pub fn own_bundle_id() -> Option<String> {
    None
}

pub fn is_main_thread() -> bool {
    true
}

pub fn separator_frame_x() -> Option<f64> {
    None
}

/// No separator off macOS, so there is no width to read either.
pub fn separator_length() -> Option<f64> {
    None
}

/// No system wake notifications off macOS, so there is nothing to observe.
pub fn set_wake_callback(_callback: WakeCallback) {}

pub fn set_collapsed(_collapsed: bool, _hidden_bundles: &[String]) -> Result<(), String> {
    Err("Menu bar hiding is only available on macOS.".into())
}
