use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, OnceLock};
use std::thread;
use std::time::Duration;

use tauri::image::Image;
use tauri::include_image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Rect, Wry};

use devvisor_core::types::Item;

use crate::wellness::{ActiveBreak, BreakKind};
use crate::EVENT_OPEN_SETTINGS;

/// Labels for the reminder actions, derived from live session state. The menu
/// is rebuilt on every right-click, so these stay current without a timer.
fn wellness_menu_state(app: &AppHandle) -> (String, String, bool) {
    let Some(state) = crate::state::from_app(app) else {
        return ("Pause reminders".into(), "Snooze reminders · 1 h".into(), false);
    };
    let paused = state.wellness_paused.load(Ordering::SeqCst);
    let snoozed = state.wellness_snoozed_until_unix.load(Ordering::SeqCst)
        > devvisor_core::util::now_unix();
    let pause_label = if paused { "Resume reminders" } else { "Pause reminders" };
    let snooze_label = if snoozed {
        "Reminders snoozed · 1 h"
    } else {
        "Snooze reminders · 1 h"
    };
    (pause_label.into(), snooze_label.into(), snoozed)
}

pub const TRAY_ID: &str = "main";

/// Permanent owner of the native status item.
///
/// `tauri::tray::TrayIcon` is an `Rc`-backed handle: when the last handle is
/// dropped, `tray-icon` calls `[NSStatusBar removeStatusItem:]`, which AppKit
/// only permits on the main run-loop queue. Worker threads routinely look the
/// icon up with `tray_by_id`; keeping one handle here means their temporary
/// drops can never tear the status item down on the wrong thread.
static TRAY_HANDLE: OnceLock<TrayIcon<Wry>> = OnceLock::new();

// Menu-bar template icons. These are baked into the binary as raw pixels; on
// macOS the alpha channel is used as a mask and the system applies the tint.
const ICON_IDLE: Image<'static> = include_image!("../../src-tauri/icons/tray/eye-idle@2x.png");
const ICON_ACTIVE: Image<'static> = include_image!("../../src-tauri/icons/tray/eye-active@2x.png");
const ICON_ATTENTION: Image<'static> =
    include_image!("../../src-tauri/icons/tray/eye-attention@2x.png");

const IDLE: u8 = 0;
const ACTIVE: u8 = 1;
const ATTENTION: u8 = 2;
static LAST_ICON: AtomicU8 = AtomicU8::new(u8::MAX);

/// Whether the status item is currently showing a countdown title, so the
/// title and icon are only rewritten on the transitions into and out of a break.
static BREAK_TITLE_SHOWN: AtomicBool = AtomicBool::new(false);

/// Small physical-pixel gap between the bottom of the tray icon and the popover.
const POPOVER_GAP: f64 = 4.0;

/// Bumped on every focus event so a pending "click outside" hide can be
/// cancelled if the popover is focused again in the meantime.
static FOCUS_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Grace period before acting on a focus loss. A tray click also takes focus
/// away from the popover; waiting briefly lets the normal toggle run first and
/// stops a re-focused popover from being closed by a stale focus-loss event.
const CLICK_OUTSIDE_GRACE: Duration = Duration::from_millis(150);

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let tooltip = tooltip(app, active_break_now(app));

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip)
        .icon(ICON_IDLE.clone())
        .icon_as_template(true)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                // Any click on the status item ends a running break: the
                // countdown gives way to the eye icon and the usual action.
                if let Some(state) = crate::state::from_app(app) {
                    crate::wellness::clear_break(&state);
                }
                refresh_break_countdown(app);
                match button {
                    MouseButton::Left => toggle_popover(app),
                    MouseButton::Right => show_tray_menu(app),
                    _ => {}
                }
            }
        })
        .build(app)?;

    // Show both pop-ups ourselves: left-click toggles the custom popover
    // window, right-click opens the native menu (rebuilt right before it
    // opens). Replacing a status-item menu on a timer dismisses open pop-ups
    // on macOS.
    let _ = tray.with_inner_tray_icon(|icon| icon.set_show_menu_on_right_click(false));

    // Created here on Tauri's main thread, so the native item is owned from the
    // right thread and outlives every temporary lookup made by a worker.
    let _ = TRAY_HANDLE.set(tray);

    Ok(())
}

/// Read the status-item frame without letting a worker thread own — and then
/// drop — a `TrayIcon` handle.
///
/// `tray_by_id` hands out an owned handle, and dropping the last one removes
/// the native item. On macOS that removal must happen on AppKit's main queue;
/// doing it from a background thread traps in
/// `-[BSServiceMainRunLoopQueue assertBarrierOnQueue]`. Keep the whole handle
/// lifetime on the main thread and ship only the plain `Rect` back.
pub fn tray_rect(app: &AppHandle) -> Option<Rect> {
    if devvisor_menubar::is_main_thread() {
        return app.tray_by_id(TRAY_ID).and_then(|tray| tray.rect().ok().flatten());
    }
    let (sender, receiver) = mpsc::channel();
    let app_for_rect = app.clone();
    app.run_on_main_thread(move || {
        let rect = app_for_rect
            .tray_by_id(TRAY_ID)
            .and_then(|tray| tray.rect().ok().flatten());
        let _ = sender.send(rect);
    })
    .ok()?;
    receiver.recv_timeout(Duration::from_millis(500)).ok().flatten()
}

/// One clock read and one break snapshot, shared by every status-item writer.
fn active_break_now(app: &AppHandle) -> Option<ActiveBreak> {
    let now = devvisor_core::util::now_unix();
    crate::state::from_app(app).and_then(|state| crate::wellness::active_break(&state, now))
}

/// What the status item displays at one instant. The countdown title and the
/// eye icon are mutually exclusive by construction: a break owns the title,
/// otherwise the icon is shown. Deciding both here, from one snapshot, stops
/// the poll and the wellness tick from showing them together when a deadline
/// passes between two separate clock reads.
fn status_item_view(active: Option<&ActiveBreak>, icon: u8) -> (Option<String>, Option<u8>) {
    match active {
        Some(active) => (
            Some(crate::wellness::format_countdown(active.remaining_seconds)),
            None,
        ),
        None => (None, Some(icon)),
    }
}

/// The only writer of the status item's title, icon and tooltip. Both the scan
/// poll and the wellness tick come through here, so every visible property is
/// derived from the same break state. The menu is deliberately *not* replaced
/// on a timer: on macOS that dismisses an open popover or native menu.
fn refresh_status_item(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let active = active_break_now(app);
    let (title, icon) = status_item_view(active.as_ref(), icon_state(app));

    let _ = tray.set_tooltip(Some(tooltip(app, active)));
    if let Some(title) = title {
        let _ = tray.set_title(Some(&title));
        BREAK_TITLE_SHOWN.store(true, Ordering::SeqCst);
    } else if BREAK_TITLE_SHOWN.swap(false, Ordering::SeqCst) {
        let _ = tray.set_title(None::<&str>);
    }
    apply_icon(&tray, icon);
}

/// Apply the menu-bar image decided by `status_item_view`. `None` means a break
/// owns the status item and the image must stay hidden.
fn apply_icon(tray: &TrayIcon<Wry>, icon: Option<u8>) {
    let Some(state) = icon else {
        if LAST_ICON.swap(u8::MAX, Ordering::Relaxed) != u8::MAX {
            let _ = tray.set_icon(None);
        }
        return;
    };
    // Avoid re-rendering the menu-bar image on every two-second poll.
    if LAST_ICON.swap(state, Ordering::Relaxed) != state {
        let image = match state {
            ACTIVE => ICON_ACTIVE.clone(),
            ATTENTION => ICON_ATTENTION.clone(),
            _ => ICON_IDLE.clone(),
        };
        let _ = tray.set_icon_with_as_template(Some(image), true);
    }
}

/// Update the cheap tray bits every poll. `show_tray_menu` rebuilds the menu
/// on demand, just before presenting it.
pub fn refresh_tray(app: &AppHandle) {
    refresh_status_item(app);
}

/// Called once a second by the wellness worker, and on a click that dismisses
/// a break. The whole status item is refreshed from one snapshot.
pub fn refresh_break_countdown(app: &AppHandle) {
    refresh_status_item(app);
}

/// Rebuild the menu from the current inventory, then open it. Doing both in one
/// place means the menu is fresh but is never replaced while it is on screen.
fn show_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
    // `show_menu` spins a nested event loop on macOS. Defer it out of the tray
    // event callback so it never runs while Tauri holds the listener lock.
    let app_for_menu = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = app_for_menu.tray_by_id(TRAY_ID) {
            let _ = tray.with_inner_tray_icon(|icon| icon.show_menu());
        }
    });
}

/// Idle when nothing is running, attention when the inventory asks for it,
/// active otherwise. See `Counts::attention` in devvisor-core.
fn icon_state(app: &AppHandle) -> u8 {
    let counts = crate::state::from_app(app)
        .and_then(|state| state.inventory.read().ok().map(|guard| guard.counts.clone()));
    match counts {
        Some(counts) if counts.servers == 0 && counts.containers == 0 => IDLE,
        Some(counts) if counts.attention => ATTENTION,
        Some(_) => ACTIVE,
        None => IDLE,
    }
}

fn tooltip(app: &AppHandle, active: Option<ActiveBreak>) -> String {
    if let Some(active) = active {
        let label = match active.kind {
            BreakKind::Eye => "Eye break",
            BreakKind::Move => "Walk break",
        };
        let left = crate::wellness::format_countdown(active.remaining_seconds);
        return format!("{label} · {left} left — click to dismiss");
    }
    let counts = crate::state::from_app(app)
        .and_then(|state| state.inventory.read().ok().map(|guard| guard.counts.clone()));
    match counts {
        Some(counts) => format!("● {} servers · {} containers", counts.servers, counts.containers),
        None => "Devvisor".into(),
    }
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let inventory = crate::state::from_app(app)
        .and_then(|state| state.inventory.read().ok().map(|guard| guard.clone()))
        .unwrap_or_default();

    let header = MenuItem::with_id(
        app,
        "header",
        format!("Devvisor — {} servers · {} containers", inventory.counts.servers, inventory.counts.containers),
        false,
        None::<&str>,
    )?;

    let mut entries: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
    entries.push(Box::new(header));
    entries.push(Box::new(PredefinedMenuItem::separator(app)?));

    for server in inventory.servers.iter().take(12) {
        let label = format!("{} · {} :{}", server.display_name, server.project.name, server.port);
        let submenu = Submenu::with_id(app, format!("server-menu:{}", server.id), label, true)?;
        let open = MenuItem::with_id(app, format!("action:{}:open", server.id), "Open in browser", true, None::<&str>)?;
        let restart = MenuItem::with_id(app, format!("action:{}:restart", server.id), "Restart", true, None::<&str>)?;
        let stop = MenuItem::with_id(app, format!("action:{}:stop", server.id), "Stop", true, None::<&str>)?;
        submenu.append(&open)?;
        submenu.append(&restart)?;
        submenu.append(&stop)?;
        entries.push(Box::new(submenu));
    }

    if inventory.servers.is_empty() {
        let empty = MenuItem::with_id(app, "empty", "No dev servers found", false, None::<&str>)?;
        entries.push(Box::new(empty));
    }

    // Containers live in `inventory.items` rather than `inventory.servers`, so
    // they need their own rows. Without these the header still reports the
    // container count but the native menu never shows which containers exist.
    let containers: Vec<_> = inventory.items.iter().filter(|item| item.kind == "container").collect();
    if !containers.is_empty() {
        entries.push(Box::new(PredefinedMenuItem::separator(app)?));
        for item in containers.into_iter().take(12) {
            let submenu = Submenu::with_id(
                app,
                format!("container-menu:{}", item.id),
                container_label(item),
                true,
            )?;
            for action in &item.actions {
                let id = format!("action:{}:{}", item.id, action.id);
                submenu.append(&MenuItem::with_id(app, id, &action.label, true, None::<&str>)?)?;
            }
            entries.push(Box::new(submenu));
        }
    }

    entries.push(Box::new(PredefinedMenuItem::separator(app)?));
    // The prune target can be Docker or Podman; derive both the action id and
    // the label from the engine's own system item.
    let system_item = inventory.items.iter().find(|item| {
        item.kind == "system" && item.actions.iter().any(|action| action.id == "prune")
    });
    let (prune_id, prune_label) = match system_item {
        Some(item) => (
            format!("action:{}:prune", item.id),
            format!("Prune {}…", item.title.trim_end_matches(" disk usage")),
        ),
        None => ("action:docker:system:prune".to_string(), "Prune…".to_string()),
    };
    let prune = MenuItem::with_id(
        app,
        &prune_id,
        &prune_label,
        inventory.docker_available,
        None::<&str>,
    )?;
    // Menu-bar hiding exists only in the macOS build; on other platforms no
    // item is added at all rather than offering a no-op.
    #[cfg(target_os = "macos")]
    {
        let collapsed = crate::menubar::status(app).collapsed;
        let label = if collapsed {
            "Show other menu bar icons"
        } else {
            "Hide other menu bar icons"
        };
        let toggle = MenuItem::with_id(app, "menubar:toggle", label, true, None::<&str>)?;
        entries.push(Box::new(toggle));
        entries.push(Box::new(PredefinedMenuItem::separator(app)?));
    }

    let (pause_label, snooze_label, snoozed) = wellness_menu_state(app);
    let wellness_pause = MenuItem::with_id(app, "wellness:pause", pause_label, true, None::<&str>)?;
    let wellness_snooze =
        MenuItem::with_id(app, "wellness:snooze", snooze_label, !snoozed, None::<&str>)?;
    let preferences = MenuItem::with_id(app, "preferences", "Preferences…", true, None::<&str>)?;
    let palette =
        MenuItem::with_id(app, "palette", "Command palette…    ⌘K", true, None::<&str>)?;
    let detach = MenuItem::with_id(app, "detach", "Open wide window", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Devvisor", true, None::<&str>)?;
    entries.push(Box::new(prune));
    entries.push(Box::new(PredefinedMenuItem::separator(app)?));
    entries.push(Box::new(wellness_pause));
    entries.push(Box::new(wellness_snooze));
    entries.push(Box::new(preferences));
    entries.push(Box::new(palette));
    entries.push(Box::new(detach));
    entries.push(Box::new(PredefinedMenuItem::separator(app)?));
    entries.push(Box::new(quit));

    let refs: Vec<&dyn IsMenuItem<Wry>> = entries.iter().map(|item| item.as_ref()).collect();
    Menu::with_items(app, &refs)
}

/// `name · image :port`, matching the server rows. Containers with no
/// published port simply omit the suffix.
fn container_label(item: &Item) -> String {
    let port = item
        .fields
        .iter()
        .find(|field| field.kind == "port")
        .map(|field| field.value.as_str());
    match port {
        Some(port) => format!("{} · {} :{}", item.title, item.subtitle, port),
        None => format!("{} · {}", item.title, item.subtitle),
    }
}

/// Action ids are `action:<item_id>:<action_id>`; item ids may themselves
/// contain colons (`docker:container:<id>`), so split at the *last* colon.
fn parse_action_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("action:")?.rsplit_once(':')
}

fn handle_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id.as_ref();
    match id {
        "quit" => app.exit(0),
        "preferences" => {
            let _ = app.emit(EVENT_OPEN_SETTINGS, ());
            toggle_popover(app);
        }
        "palette" => {
            show_popover(app);
            let _ = app.emit(crate::EVENT_OPEN_PALETTE, ());
        }
        "detach" => {
            let _ = crate::commands::open_detached_window(app.clone());
        }
        "wellness:pause" => {
            if let Some(state) = crate::state::from_app(app) {
                let paused = !state.wellness_paused.load(Ordering::SeqCst);
                state.wellness_paused.store(paused, Ordering::SeqCst);
                state.wellness_generation.fetch_add(1, Ordering::SeqCst);
            }
        }
        "wellness:snooze" => {
            if let Some(state) = crate::state::from_app(app) {
                let until = devvisor_core::util::now_unix() + crate::wellness::SNOOZE_SECONDS;
                state.wellness_snoozed_until_unix.store(until, Ordering::SeqCst);
                state.wellness_generation.fetch_add(1, Ordering::SeqCst);
            }
        }
        #[cfg(target_os = "macos")]
        "menubar:toggle" => crate::menubar::toggle(app),
        _ => {
            if let Some((item_id, action_id)) = parse_action_id(id) {
                execute(app, item_id, action_id);
            }
        }
    }
}

fn execute(app: &AppHandle, item_id: &str, action_id: &str) {
    let Some(state) = crate::state::from_app(app) else { return };
    let _ = crate::actions::perform_action(&state, app, item_id, action_id, None, false);
}

/// Whether the wide window is the surface the user currently sees. Visibility
/// is the source of truth: the unified mode switch keeps exactly one surface
/// visible at a time, so no extra state is needed.
pub fn detached_is_active(app: &AppHandle) -> bool {
    app.get_webview_window("detached")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

/// Invalidate any "click outside" hide still pending from an earlier focus
/// loss, so it cannot dismiss a surface that is being revealed on purpose.
pub fn cancel_pending_hide() {
    FOCUS_GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// Bring the wide window to the front. A collapsed wide window stays alive, so
/// focusing alone could leave it behind other apps: show it first. Hide the
/// popover here as well, so the one-surface invariant holds even when both
/// windows were left visible by an earlier state.
fn reveal_detached(app: &AppHandle) {
    // Tray clicks, hotkeys, deep links and the CLI all come through here; the
    // wide window is being revealed, so keep the app in ⌘-Tab.
    crate::activation::sync(app, true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    cancel_pending_hide();
    if let Some(window) = app.get_webview_window("detached") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn toggle_popover(app: &AppHandle) {
    // The menu-bar icon targets the visible surface: while the wide window is
    // open it only focuses that, never a second popover.
    if detached_is_active(app) {
        reveal_detached(app);
        return;
    }
    let Some(window) = app.get_webview_window("main") else { return };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    reveal_popover(app);
}

/// Reveal the current surface — the wide window when it is open, the popover
/// otherwise — without toggling anything shut. Used by hotkeys, deep links and
/// the local CLI, which must always leave the UI open.
pub fn show_popover(app: &AppHandle) {
    if detached_is_active(app) {
        reveal_detached(app);
        return;
    }
    reveal_popover(app);
}

/// Show and focus the popover. This direct version deliberately skips the
/// surface check in `show_popover`: collapsing back from the wide window must
/// not focus a wide window it just hid.
pub(crate) fn reveal_popover(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    if window.is_visible().unwrap_or(false) {
        let _ = window.set_focus();
        return;
    }
    // Read the live status-item frame instead of guessing from the monitor
    // edge: on macOS other menu-bar extras sit to the right of our icon, so
    // anchoring to the screen corner leaves the popover offset from the icon.
    let icon_rect = tray_rect(app);
    position_near_tray(&window, icon_rect);
    // Opening on purpose supersedes any "click outside" hide still pending
    // from a previous focus loss.
    cancel_pending_hide();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Whether a horizontal centre falls within any monitor's x span.
///
/// Only x matters here. macOS slides the whole menu bar off the top of the
/// screen while a full-screen app is active, so a status item's y is routinely
/// outside every monitor without the icon being lost. Treating that as a lost
/// icon would reveal everything and switch hiding off every time the user
/// plays a video full screen.
fn x_within_monitors(x: f64, spans: &[(i32, i32)]) -> bool {
    spans
        .iter()
        .any(|&(left, right)| x >= left as f64 && x <= right as f64)
}

/// Whether Devvisor's own status item is still horizontally on a display. The
/// menu-bar hiding engine can push icons off the left edge; if our eye icon
/// ends up there the user can no longer click it, so callers must fail open.
/// The vertical position is deliberately ignored — see `x_within_monitors`.
pub fn tray_icon_is_on_screen(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return true;
    };
    let Some(rect) = tray_rect(app) else {
        // No frame yet (early launch or a busy main thread): not enough
        // evidence to revert a collapse.
        return true;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let position = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    if size.width <= 0.0 || size.height <= 0.0 {
        // The status item exists but has no image yet; its frame is not a
        // reliable signal during the first moments of launch.
        return true;
    }
    let Ok(monitors) = window.available_monitors() else {
        return true;
    };
    let spans: Vec<(i32, i32)> = monitors
        .into_iter()
        .map(|monitor| {
            let origin = monitor.position();
            let extent = monitor.size();
            (origin.x, origin.x + extent.width as i32)
        })
        .collect();
    x_within_monitors(position.x + size.width / 2.0, &spans)
}

/// Close the popover when the user clicks outside of it.
///
/// The webview only receives clicks inside its own window, so this has to be
/// handled natively: losing focus is the signal that the user clicked the
/// desktop, another app, or the menu bar instead of the popover.
pub fn install_click_outside_to_close(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(true) => {
            // The popover is (again) the focused window. Invalidate any hide
            // queued by a transient focus loss during show / tray clicks.
            FOCUS_GENERATION.fetch_add(1, Ordering::SeqCst);
        }
        tauri::WindowEvent::Focused(false) => {
            let generation = FOCUS_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            let app = handle.clone();
            thread::spawn(move || {
                thread::sleep(CLICK_OUTSIDE_GRACE);
                // A newer focus event supersedes this one — the popover was
                // re-shown or re-focused, so leave it open.
                if FOCUS_GENERATION.load(Ordering::SeqCst) != generation {
                    return;
                }
                if let Some(window) = app.get_webview_window("main") {
                    if window.is_visible().unwrap_or(false) {
                        let _ = window.hide();
                    }
                }
            });
        }
        _ => {}
    });
}

fn position_near_tray(window: &tauri::WebviewWindow<Wry>, icon_rect: Option<Rect>) {
    let size = window.outer_size().unwrap_or_else(|_| PhysicalSize::new(380, 520));
    // The macOS tray rect is already physical, but `to_physical` is a no-op in
    // that case and converts correctly on platforms that report logical units.
    let icon = icon_rect.map(|rect| {
        let scale = window.scale_factor().unwrap_or(1.0);
        let position = rect.position.to_physical::<f64>(scale);
        let size = rect.size.to_physical::<f64>(scale);
        (position.x, position.y, size.width, size.height)
    });

    // Clamp to the monitor hosting the icon: with "Displays have separate
    // Spaces" the menu bar can live on a display other than the window's.
    // Compare in physical pixels throughout to avoid scale-factor ambiguity.
    let monitor = icon
        .and_then(|(x, y, width, height)| {
            let (center_x, center_y) = (x + width / 2.0, y + height / 2.0);
            window.available_monitors().ok()?.into_iter().find(|monitor| {
                let origin = monitor.position();
                let size = monitor.size();
                center_x >= origin.x as f64
                    && center_x <= origin.x as f64 + size.width as f64
                    && center_y >= origin.y as f64
                    && center_y <= origin.y as f64 + size.height as f64
            })
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    let monitor_geometry = monitor.map(|monitor| {
        let origin = monitor.position();
        let size = monitor.size();
        (origin.x, origin.y, size.width as i32, size.height as i32)
    });

    if let Some((x, y)) = popover_origin(
        icon,
        monitor_geometry,
        (size.width as i32, size.height as i32),
    ) {
        let _ = window.set_position(PhysicalPosition { x, y });
    }
}

/// Top-left origin (in physical pixels) for the popover. When the tray icon
/// rect is known, centre the popover under the icon and drop it just below;
/// otherwise fall back to the old "near the right edge" placement. The result
/// is clamped so the whole window stays on the monitor.
fn popover_origin(
    icon: Option<(f64, f64, f64, f64)>,
    monitor: Option<(i32, i32, i32, i32)>,
    window: (i32, i32),
) -> Option<(i32, i32)> {
    let (window_width, window_height) = window;
    let (mut x, mut y) = match icon {
        Some((icon_x, icon_y, icon_width, icon_height)) => (
            (icon_x + icon_width / 2.0 - window_width as f64 / 2.0).round() as i32,
            (icon_y + icon_height + POPOVER_GAP).round() as i32,
        ),
        None => {
            let (monitor_x, monitor_y, monitor_width, _) = monitor?;
            (monitor_x + monitor_width - window_width - 12, monitor_y + 32)
        }
    };
    if let Some((monitor_x, monitor_y, monitor_width, monitor_height)) = monitor {
        x = x.max(monitor_x).min(monitor_x + monitor_width - window_width);
        y = y.max(monitor_y).min(monitor_y + monitor_height - window_height);
    }
    Some((x, y))
}

#[cfg(test)]
mod tests {
    use devvisor_core::types::ItemField;

    use crate::wellness::{ActiveBreak, BreakKind};

    use super::{
        container_label, parse_action_id, popover_origin, status_item_view, x_within_monitors,
        ACTIVE, ATTENTION, IDLE, Item,
    };

    fn container(fields: Vec<ItemField>) -> Item {
        Item {
            id: "docker:container:abc123".into(),
            source: "docker".into(),
            kind: "container".into(),
            title: "web".into(),
            subtitle: "nginx:latest".into(),
            icon: "docker".into(),
            icon_data: None,
            icon_path: None,
            status: "running".into(),
            fields,
            actions: Vec::new(),
            relations: Default::default(),
            child_pids: Vec::new(),
        }
    }

    #[test]
    fn container_label_shows_name_image_and_published_port() {
        let item = container(vec![ItemField::new("Port", "8080", "port")]);
        assert_eq!(container_label(&item), "web · nginx:latest :8080");
    }

    #[test]
    fn container_label_omits_missing_port() {
        assert_eq!(container_label(&container(Vec::new())), "web · nginx:latest");
    }

    #[test]
    fn action_id_splits_at_last_colon() {
        let id = "action:docker:container:abc123:stop";
        assert_eq!(parse_action_id(id), Some(("docker:container:abc123", "stop")));
        assert_eq!(parse_action_id("quit"), None);
    }

    #[test]
    fn popover_is_centred_under_the_tray_icon() {
        let monitor = Some((0, 0, 1600, 1000));
        let window = (380, 520);
        // Icon is well to the left of the screen edge, where macOS places
        // status items before the clock and Control Center.
        let icon = Some((1000.0, 0.0, 24.0, 48.0));

        assert_eq!(popover_origin(icon, monitor, window), Some((822, 52)));
    }

    #[test]
    fn icon_x_is_on_screen_without_considering_y() {
        // Two monitors: the primary at x 0..1600 and one to its left on
        // negative x coordinates.
        let spans = [(-1200, 0), (0, 1600)];

        // A full-screen video slides the menu bar above the screen (y < 0),
        // but the icon's x is still valid — that must not read as "lost".
        assert!(x_within_monitors(900.0, &spans));
        assert!(x_within_monitors(-400.0, &spans));
        // Only a genuinely off-edge icon (pushed left by the separator) fails.
        assert!(!x_within_monitors(1700.0, &spans));
        assert!(!x_within_monitors(-1300.0, &spans));
    }

    #[test]
    fn popover_is_clamped_to_the_monitor() {
        let monitor = Some((0, 0, 1000, 800));
        let window = (380, 520);
        // Icon near the right edge: centring would push the window off screen.
        let icon = Some((980.0, 0.0, 24.0, 48.0));

        let (x, y) = popover_origin(icon, monitor, window).unwrap();
        assert_eq!(x, 620, "right edge must stay on screen");
        assert_eq!(y, 52);
        assert!(x + window.0 <= 1000);
    }

    #[test]
    fn popover_falls_back_to_the_monitor_edge_without_an_icon() {
        let monitor = Some((0, 0, 1600, 1000));
        let window = (380, 520);

        assert_eq!(popover_origin(None, monitor, window), Some((1208, 32)));
    }

    #[test]
    fn popover_needs_either_an_icon_or_a_monitor() {
        assert_eq!(popover_origin(None, None, (380, 520)), None);
    }

    #[test]
    fn an_active_break_shows_only_the_countdown() {
        let active = ActiveBreak {
            kind: BreakKind::Eye,
            remaining_seconds: 20,
        };
        let (title, icon) = status_item_view(Some(&active), IDLE);
        assert_eq!(title.as_deref(), Some("0:20"));
        assert_eq!(icon, None);
    }

    #[test]
    fn no_break_shows_only_the_eye_icon() {
        for state in [IDLE, ACTIVE, ATTENTION] {
            let (title, icon) = status_item_view(None, state);
            assert_eq!(title, None);
            assert_eq!(icon, Some(state));
        }
    }

    #[test]
    fn the_countdown_and_eye_icon_are_never_shown_together() {
        let breaks = [
            None,
            Some(ActiveBreak {
                kind: BreakKind::Eye,
                remaining_seconds: 1,
            }),
            Some(ActiveBreak {
                kind: BreakKind::Move,
                remaining_seconds: 300,
            }),
        ];
        for state in [IDLE, ACTIVE, ATTENTION] {
            for active in &breaks {
                let (title, icon) = status_item_view(active.as_ref(), state);
                assert!(
                    title.is_none() || icon.is_none(),
                    "title {title:?} and icon {icon:?} cannot coexist"
                );
            }
        }
    }
}
