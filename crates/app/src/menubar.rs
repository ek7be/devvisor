//! Menu-bar hiding lifecycle: startup preparation, settings application and a
//! small resync worker. All platform work lives in `devvisor-menubar`, which is
//! a stub on Linux and Windows.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use devvisor_core::settings::Settings;
use devvisor_menubar::{MenuBarApp, MenuBarStatus};
use tauri::{AppHandle, Emitter, Manager};

/// How often the worker checks the running-app set and our own icon position.
const RESYNC_INTERVAL: Duration = Duration::from_secs(5);
/// Time to let macOS reflow the menu bar before checking our own status item.
const ICON_CHECK_DELAY: Duration = Duration::from_millis(500);
/// Time to let the WindowServer rebuild the status items after a wake before
/// re-applying the collapse. Too short and the OS would undo our change
/// again; too long and the bar sits revealed for no reason.
const WAKE_SETTLE_DELAY: Duration = Duration::from_millis(1_500);

static STOP_RESYNC: AtomicBool = AtomicBool::new(false);
static LAST_SNAPSHOT: Mutex<Option<Vec<String>>> = Mutex::new(None);
/// Counts the wake notifications that arrived. A reaction run captured a
/// sequence number; if a later notification has moved the counter by the time
/// the run wakes from its settle delay, a newer run is acting instead.
static WAKE_SEQ: AtomicU64 = AtomicU64::new(0);

fn hidden_bundles(app: &AppHandle) -> Vec<String> {
    crate::state::from_app(app)
        .and_then(|state| state.settings.read().ok().map(|settings| settings.menu_bar.hidden_bundles.clone()))
        .unwrap_or_default()
}

fn settings(app: &AppHandle) -> Settings {
    crate::state::from_app(app)
        .and_then(|state| state.settings.read().ok().map(|guard| guard.clone()))
        .unwrap_or_default()
}

/// The switch is the persisted state: on means icons are hidden, including
/// after a restart. There must still be a selection to act on — with an empty
/// list the native engine would allow every app and hide nothing.
fn should_auto_collapse(settings: &Settings) -> bool {
    settings.menu_bar.enabled && !settings.menu_bar.hidden_bundles.is_empty()
}

/// The apps running when hiding is first enabled, minus Devvisor itself. This
/// gives an empty selection a real meaning ("hide the other icons") instead of
/// leaving the switch on with nothing hidden.
fn default_hidden_bundles() -> Vec<String> {
    let own = devvisor_menubar::own_bundle_id();
    let mut ids: Vec<String> = devvisor_menubar::list_apps()
        .into_iter()
        .map(|app| app.bundle_id)
        .filter(|id| own.as_ref().map(|own| !id.eq_ignore_ascii_case(own)).unwrap_or(true))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Fill in a missing selection once, so a switch saved as on actually hides
/// something. Returns whether anything changed and needs persisting.
fn ensure_selection(settings: &mut Settings) -> bool {
    if settings.menu_bar.enabled && settings.menu_bar.hidden_bundles.is_empty() {
        settings.menu_bar.hidden_bundles = default_hidden_bundles();
        true
    } else {
        false
    }
}

/// Keep memory and the settings file in step, so a hide from the tray menu
/// survives a restart just like one from Settings.
fn persist_settings(app: &AppHandle, settings: &Settings) {
    let Some(state) = crate::state::from_app(app) else { return };
    if let Ok(mut guard) = state.settings.write() {
        *guard = settings.clone();
    }
    if let Ok(directory) = app.path().app_data_dir() {
        if let Err(error) = crate::config::save(&directory, settings) {
            eprintln!("Could not persist the menu bar switch: {error}");
        }
    }
}

/// Persist the switch and apply it to the bar right now.
fn set_switch(app: &AppHandle, enabled: bool) {
    let mut next = settings(app);
    next.menu_bar.enabled = enabled;
    ensure_selection(&mut next);
    persist_settings(app, &next);
    apply_collapsed(app, enabled);
}

/// Called from Tauri's setup, on the main thread so AppKit objects are created
/// in the right place. The length engine adds its separator here; on macOS the
/// separator must be created before the tray icon for our own icon to end up on
/// the visible side of it. The checks below guard against a different layout
/// on another machine rather than relying on that ordering alone.
pub fn prepare(app: &AppHandle) {
    install_wake_reaction(app.clone());
    devvisor_menubar::prepare();
    let mut saved = settings(app);
    if !saved.menu_bar.enabled {
        return;
    }
    // An older file (or a first-time user) can have the switch on with no
    // selection. Seed it so the restored state matches what the user sees.
    if ensure_selection(&mut saved) {
        persist_settings(app, &saved);
    }
    if !should_auto_collapse(&saved) {
        return;
    }
    apply_collapsed(app, true);
    start_resync_worker(app.clone());
}

pub fn status(app: &AppHandle) -> MenuBarStatus {
    devvisor_menubar::status(&hidden_bundles(app))
}

pub fn list_apps() -> Vec<MenuBarApp> {
    devvisor_menubar::list_apps()
}

/// Horizontal centre of Devvisor's own status item, in physical pixels.
fn eye_icon_x(app: &AppHandle) -> Option<f64> {
    let window = app.get_webview_window("main")?;
    // `tray_by_id` returns an owned handle whose last drop removes the native
    // status item — only safe on AppKit's main thread. `tray_rect` keeps that
    // handle on the main thread and returns plain data, so this works from the
    // resync worker and Tauri command threads too.
    let rect = crate::tray::tray_rect(app)?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let position = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    if size.width <= 0.0 || size.height <= 0.0 {
        return None;
    }
    Some(position.x + size.width / 2.0)
}

/// The length engine hides everything to the LEFT of its separator. `eye_x` is
/// in physical pixels (Tauri), `separator_x` in AppKit points, hence the scale.
fn is_on_hidden_side(eye_x: f64, separator_x: f64, scale: f64) -> bool {
    eye_x < separator_x * scale
}

/// Reading an NSStatusItem's frame must happen on AppKit's main thread. From a
/// worker thread, queue the read there and wait briefly for the answer.
fn separator_x(app: &AppHandle) -> Option<f64> {
    if devvisor_menubar::is_main_thread() {
        return devvisor_menubar::separator_frame_x();
    }
    let (sender, receiver) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(devvisor_menubar::separator_frame_x());
    })
    .ok()?;
    receiver.recv_timeout(Duration::from_millis(500)).ok().flatten()
}

/// Reading the separator's width must happen on AppKit's main thread; queue
/// the read there from a worker thread. `None` on the native engine, which has
/// no separator, so the wake reaction is the only guard it needs.
fn separator_length(app: &AppHandle) -> Option<f64> {
    if devvisor_menubar::is_main_thread() {
        return devvisor_menubar::separator_length();
    }
    let (sender, receiver) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(devvisor_menubar::separator_length());
    })
    .ok()?;
    receiver.recv_timeout(Duration::from_millis(500)).ok().flatten()
}

/// Whether a separator width means the bar slid back after a wake. The native
/// engine has no separator (`None`): its assertion is re-asserted by the wake
/// reaction alone.
fn separator_needs_reapply(length: Option<f64>) -> bool {
    match length {
        None => false,
        Some(value) => value < devvisor_menubar::COLLAPSED_LENGTH,
    }
}

/// Whether a wake reaction run should still act, given the latest wake
/// sequence number and the one the run captured when its notification
/// arrived. macOS often posts several notifications for one wake (system
/// wake, screens wake, session becomes active); only the newest run re-applies
/// the bar, so the OS is not asked three times in a row.
fn wake_run_is_current(latest_seq: u64, run_seq: u64) -> bool {
    latest_seq == run_seq
}

/// The system drops the hidden state across a sleep: the native assertion is
/// released and the WindowServer rebuilds the status items. Nothing else
/// notices, because the running-app set does not change, so the wake
/// notification is the only chance to put the bar back. Runs off the main
/// thread — `activate_native` blocks on its completion handler.
fn react_after_wake(app: &AppHandle) {
    let saved = settings(app);
    if !should_auto_collapse(&saved) {
        return;
    }
    let collapsed = devvisor_menubar::status(&saved.menu_bar.hidden_bundles).collapsed;
    if !collapsed {
        return;
    }
    // `apply_collapsed` is silent on success; its failure path already fails
    // open (reveal everything, turn the switch off), which is the right
    // behaviour for a re-apply the OS will not confirm either.
    apply_collapsed(app, true);
}

/// Install the app-level reaction the macOS engine invokes on a wake or a new
/// login session. Several notifications can arrive for one wake; a sequence
/// number lets all but the newest run bow out during the settle delay.
fn install_wake_reaction(app: AppHandle) {
    let callback: devvisor_menubar::WakeCallback = Box::new(move || {
        let run_seq = WAKE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        thread::spawn(move || {
            thread::sleep(WAKE_SETTLE_DELAY);
            if !wake_run_is_current(WAKE_SEQ.load(Ordering::SeqCst), run_seq) {
                return;
            }
            react_after_wake(&app);
        });
    });
    devvisor_menubar::set_wake_callback(callback);
}

/// If the user dragged our eye icon to the hidden side of the separator,
/// collapsing would hide Devvisor too, leaving no way to interact with the app.
fn collapse_would_hide_own_icon(app: &AppHandle) -> bool {
    let Some(eye_x) = eye_icon_x(app) else { return false };
    let Some(separator_x_points) = separator_x(app) else {
        return false; // Native engine has no separator.
    };
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    is_on_hidden_side(eye_x, separator_x_points, scale)
}

/// Whether our own status item has ended up somewhere the user cannot click.
///
/// The length engine pushes icons to the LEFT of its separator, so crossing
/// that separator is the precise signal that our eye icon is about to vanish.
/// When no separator can be read (notably the native engine) the fallback
/// checks that the icon is still horizontally on a display. Both checks ignore
/// y on purpose: macOS hides the entire menu bar while a full-screen app is
/// active, and that normal behaviour must never fail open and turn hiding off.
fn own_icon_is_lost(app: &AppHandle) -> bool {
    if collapse_would_hide_own_icon(app) {
        return true;
    }
    !crate::tray::tray_icon_is_on_screen(app)
}

fn notice(app: &AppHandle, message: &str) {
    // The popover is often closed when the user tries to hide icons from the
    // tray menu, so the in-app toast alone is not enough. Deliver the same
    // explanation to the OS notification centre as well.
    crate::notifications::show_notification(app, "Menu bar icons", message);
    let _ = app.emit(crate::EVENT_MENU_BAR_NOTICE, message.to_string());
}

/// The bar could not be put into the state the switch claims. Turn the switch
/// off so the UI always matches what is actually visible.
fn disable_switch(app: &AppHandle) {
    let mut next = settings(app);
    next.menu_bar.enabled = false;
    persist_settings(app, &next);
}

fn apply_collapsed(app: &AppHandle, collapsed: bool) {
    if collapsed && collapse_would_hide_own_icon(app) {
        notice(
            app,
            "Devvisor's eye icon is on the hidden side of the bar separator. Drag it to the right before hiding icons.",
        );
        disable_switch(app);
        return;
    }
    let hidden = hidden_bundles(app);
    if let Err(error) = devvisor_menubar::set_collapsed(collapsed, &hidden) {
        eprintln!("Could not change menu bar visibility: {error}");
        notice(
            app,
            "macOS did not confirm the menu bar change, so all icons stay visible. Try turning hiding on again.",
        );
        disable_switch(app);
        return;
    }
    if collapsed {
        remember_snapshot();
        verify_icon_after_collapse(app.clone());
    }
}

/// If a macOS layout change or a drag pushes Devvisor's own eye icon
/// off-screen, the user loses the only way to interact with the app. Fail open:
/// reveal everything and turn the switch off, so the Settings toggle never
/// claims the bar is hidden when it is not.
fn restore_own_icon(app: &AppHandle) {
    eprintln!("Menu bar: own icon left the screen; restoring the bar");
    apply_collapsed(app, false);
    disable_switch(app);
    notice(
        app,
        "Devvisor's eye icon left the visible part of the menu bar, so all icons were shown again. Turn hiding back on once the icon is back on screen.",
    );
}

#[cfg(target_os = "macos")]
fn verify_icon_after_collapse(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(ICON_CHECK_DELAY);
        if own_icon_is_lost(&app) {
            restore_own_icon(&app);
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn verify_icon_after_collapse(_app: AppHandle) {}

pub fn set_collapsed(app: &AppHandle, collapsed: bool) {
    // The tray menu is a full switch too: persist it so a hide made there is
    // still in effect on the next launch.
    set_switch(app, collapsed);
    if collapsed {
        start_resync_worker(app.clone());
    }
}

pub fn toggle(app: &AppHandle) {
    let collapsed = !devvisor_menubar::status(&hidden_bundles(app)).collapsed;
    set_collapsed(app, collapsed);
}

enum SettingsSaveAction {
    Collapse,
    Reveal,
    Keep,
}

/// What a saved envelope should do to the bar *right now*. The switch is the
/// persisted state, so an enabled envelope collapses and a disabled one
/// reveals. `Keep` is only possible for an on switch with no apps to hide —
/// a transient state that `ensure_selection` normally fills in.
fn settings_save_action(settings: &Settings) -> SettingsSaveAction {
    if should_auto_collapse(settings) {
        SettingsSaveAction::Collapse
    } else if !settings.menu_bar.enabled {
        SettingsSaveAction::Reveal
    } else {
        SettingsSaveAction::Keep
    }
}

/// Apply a saved settings envelope to the bar.
pub fn apply_settings(app: &AppHandle, settings: &Settings) {
    let mut next = settings.clone();
    if ensure_selection(&mut next) {
        persist_settings(app, &next);
    }
    let collapsed = devvisor_menubar::status(&next.menu_bar.hidden_bundles).collapsed;
    match settings_save_action(&next) {
        SettingsSaveAction::Collapse => {
            // The switch toggle already collapsed the bar. Re-applying here
            // would schedule a second off-screen check for the same change.
            if !collapsed {
                apply_collapsed(app, true);
            }
            start_resync_worker(app.clone());
        }
        SettingsSaveAction::Reveal => {
            if collapsed {
                apply_collapsed(app, false);
            }
        }
        SettingsSaveAction::Keep => {}
    }
}

fn snapshot() -> Vec<String> {
    let mut ids: Vec<String> = list_apps().into_iter().map(|app| app.bundle_id).collect();
    ids.sort();
    ids
}

fn remember_snapshot() {
    if let Ok(mut slot) = LAST_SNAPSHOT.lock() {
        *slot = Some(snapshot());
    }
}

/// While the bar is collapsed, re-activate the allow-list when the running-app
/// set changes, and watch for the eye icon being dragged into the hidden zone.
fn start_resync_worker(app: AppHandle) {
    // The worker is a singleton for the process; a settings save must not
    // start a second one.
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || loop {
        thread::sleep(RESYNC_INTERVAL);
        if STOP_RESYNC.load(Ordering::Relaxed) {
            break;
        }
        let enabled = settings(&app).menu_bar.enabled;
        let collapsed = devvisor_menubar::status(&hidden_bundles(&app)).collapsed;
        if !enabled || !collapsed {
            continue;
        }
        if own_icon_is_lost(&app) {
            restore_own_icon(&app);
            continue;
        }
        let current = snapshot();
        let changed = LAST_SNAPSHOT
            .lock()
            .map(|slot| slot.as_ref() != Some(&current))
            .unwrap_or(false);
        if changed {
            apply_collapsed(&app, true);
            remember_snapshot();
            continue;
        }
        // The set of running apps is unchanged, but the length engine can
        // still have lost its inflated separator across a sleep that produced
        // no wake notification reaching us. A separator back at its resting
        // width means the hidden icons slid into view again.
        if separator_needs_reapply(separator_length(&app)) {
            apply_collapsed(&app, true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_collapse_follows_the_switch_and_needs_a_selection() {
        let mut settings = Settings::default();
        assert!(!should_auto_collapse(&settings));

        // The switch is persisted, but with nothing selected the native engine
        // has no work to do. `ensure_selection` fills this in at runtime.
        settings.menu_bar.enabled = true;
        assert!(!should_auto_collapse(&settings));

        settings.menu_bar.hidden_bundles = vec!["com.example.app".into()];
        assert!(should_auto_collapse(&settings));

        settings.menu_bar.enabled = false;
        assert!(!should_auto_collapse(&settings));
    }

    #[test]
    fn a_saved_switch_envelope_collapses_or_reveals() {
        let mut settings = Settings::default();
        settings.menu_bar.enabled = true;
        assert!(matches!(settings_save_action(&settings), SettingsSaveAction::Keep));

        settings.menu_bar.hidden_bundles = vec!["com.example.app".into()];
        assert!(matches!(settings_save_action(&settings), SettingsSaveAction::Collapse));

        settings.menu_bar.enabled = false;
        assert!(matches!(settings_save_action(&settings), SettingsSaveAction::Reveal));
    }

    #[test]
    fn only_an_icon_left_of_the_separator_is_on_the_hidden_side() {
        // 2x Retina: AppKit points are half the physical coordinates.
        assert!(is_on_hidden_side(1_500.0, 1_000.0, 2.0));
        assert!(!is_on_hidden_side(2_100.0, 1_000.0, 2.0));
        assert!(!is_on_hidden_side(2_000.0, 1_000.0, 2.0));
    }

    #[test]
    fn a_reset_separator_width_needs_a_reapply_but_the_native_engine_does_not() {
        // Native engine: no separator, the wake reaction covers it alone.
        assert!(!separator_needs_reapply(None));
        // Still holding the collapsed width.
        assert!(!separator_needs_reapply(Some(devvisor_menubar::COLLAPSED_LENGTH)));
        // The WindowServer reset it back to a resting width.
        assert!(separator_needs_reapply(Some(20.0)));
    }

    #[test]
    fn only_the_newest_wake_reaction_run_acts() {
        // Three notifications for one wake bump the counter to 3; the runs
        // that captured 1 and 2 bow out, the third one acts.
        assert!(!wake_run_is_current(3, 1));
        assert!(!wake_run_is_current(3, 2));
        assert!(wake_run_is_current(3, 3));
    }
}
