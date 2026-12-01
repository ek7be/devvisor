//! Menu-bar icon hiding.
//!
//! This is a **macOS-only** feature. On Linux and Windows the crate exposes a
//! stub that reports the feature as unsupported, so callers never need to know
//! which OS they are on. The UI hides the whole section on those platforms.
//!
//! On macOS two engines are available:
//!
//! * `length` — a separator status item whose width is inflated until every
//!   icon to its left is pushed off-screen. This is the classic Hidden Bar
//!   trick: it needs no permission and no private API. It stops working on
//!   macOS 27, where the menu bar was re-architected.
//! * `native` — the menu-bar visibility restriction behind macOS 27's
//!   assessment mode. `MenuBarClientCore` is a private framework, so it is
//!   resolved at runtime: if Apple removes or renames it, the engine reports
//!   itself unavailable and we fall back rather than crashing at launch.
//!
//! macOS drops both engines' hiding effect across a system sleep: the
//! assessment-mode assertion is released, and the WindowServer rebuilds the
//! status items, resetting an inflated separator length. The engine therefore
//! observes the wake notifications and hands them to the app-level callback
//! set with `set_wake_callback`, which re-applies the collapse.
//!
//! Hiding is per bundle identifier. An explicit allow-list is built from the
//! running apps each time the bar collapses, so no Accessibility permission is
//! required — the private API takes bundle ids, not icon positions.

use serde::{Deserialize, Serialize};

/// The width used to push icons off-screen. macOS caps `NSStatusItem.length`
/// at 10,000 pt, which is wider than any current display, so it works on every
/// monitor without having to measure the widest one. Exported so callers can
/// tell a holding separator from one the OS reset across a sleep. The stub
/// engine has no separator at all, so off macOS it only ever matters through
/// `separator_needs_reapply`, which sees `None` first.
pub const COLLAPSED_LENGTH: f64 = 10_000.0;

/// App-level reaction to a system wake, installed by the app crate and invoked
/// by the macOS engine when the machine wakes or a login session becomes
/// active. The app-agnostic type keeps the engine free of Tauri types.
pub type WakeCallback = Box<dyn Fn() + Send + Sync>;

/// One running app that owns (or may own) a menu-bar icon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuBarApp {
    pub bundle_id: String,
    pub name: String,
}

/// Snapshot of the hiding engine, safe to render directly in the webview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuBarStatus {
    /// False on Linux and Windows, and on macOS builds with neither engine.
    pub supported: bool,
    /// `native`, `length` or `unsupported`.
    pub mode: String,
    /// Whether the native restriction can actually be activated right now.
    pub active: bool,
    /// Whether icons are currently hidden.
    pub collapsed: bool,
    /// Short, human-readable explanation of the current state.
    pub detail: String,
}

impl MenuBarStatus {
    pub fn unsupported() -> Self {
        Self {
            supported: false,
            mode: "unsupported".into(),
            active: false,
            collapsed: false,
            detail: "Menu bar hiding is only available on macOS.".into(),
        }
    }
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod stub;
#[cfg(not(target_os = "macos"))]
pub use stub::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_status_is_safe_default() {
        let status = MenuBarStatus::unsupported();
        assert!(!status.supported);
        assert!(!status.active);
        assert!(!status.collapsed);
        assert_eq!(status.mode, "unsupported");
    }
}
