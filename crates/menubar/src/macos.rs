//! macOS implementation of menu-bar icon hiding.
//!
//! `prepare()` is called from Tauri's `setup`, i.e. on the main thread, which is
//! where the separator `NSStatusItem` is created. All later calls only set a
//! length or hold a framework-level assertion, so they are safe from an invoke
//! handler thread.

use std::ffi::CString;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{msg_send, sel, AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSImage, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceSessionDidBecomeActiveNotification,
};
use objc2_foundation::{
    NSArray, NSBundle, NSClassFromString, NSData, NSNotificationCenter, NSNotification,
    NSNumber, NSSize, NSString,
};

use super::{COLLAPSED_LENGTH, MenuBarApp, MenuBarStatus};

/// Private framework used by macOS 27's assessment mode. Resolved with dlopen
/// so a future macOS that removes it degrades to the length engine.
const FRAMEWORK_PATH: &str =
    "/System/Library/PrivateFrameworks/MenuBarClientCore.framework/MenuBarClientCore";
const CONFIG_CLASS: &str = "MBAssessmentModeConfiguration";
const ASSERTION_CLASS: &str = "MBAssessmentModeAssertion";

/// The width used to push icons off-screen is `crate::COLLAPSED_LENGTH`,
/// defined once at crate level so the Windows/Linux stub build exports it too.
const EXPANDED_LENGTH: f64 = 20.0;

/// AppKit objects are not `Send`/`Sync` in objc2, but these two are only ever
/// touched behind a mutex and always from the same few call sites.
struct HeldObject(*mut AnyObject);
unsafe impl Send for HeldObject {}
struct HeldStatusItem(*mut NSStatusItem);
unsafe impl Send for HeldStatusItem {}

static COLLAPSED: AtomicBool = AtomicBool::new(false);
static NATIVE_AVAILABLE: OnceLock<bool> = OnceLock::new();
static ASSERTION: Mutex<Option<HeldObject>> = Mutex::new(None);
static SEPARATOR: Mutex<Option<HeldStatusItem>> = Mutex::new(None);
/// Tokens for the wake observers registered below. They are never removed:
/// the observers live for the whole process, and dropping a block-based
/// observer would deregister it. Raw pointers because the returned observer
/// object is not `Send`; like the other held AppKit objects in this module,
/// they are only kept alive, never dereferenced again.
struct HeldObserver(#[allow(dead_code)] *mut ProtocolObject<dyn NSObjectProtocol>);
unsafe impl Send for HeldObserver {}
unsafe impl Sync for HeldObserver {}
static WAKE_OBSERVERS: Mutex<Vec<HeldObserver>> = Mutex::new(Vec::new());
/// App-level reaction to a system wake, set once by the app crate before any
/// notification can arrive.
static WAKE_HOOK: Mutex<Option<crate::WakeCallback>> = Mutex::new(None);

/// Bundle id of the running app, used to keep our own icon in the allow-list
/// and to exclude it from the initial "hide everything else" selection.
pub fn own_bundle_id() -> Option<String> {
    let bundle = NSBundle::mainBundle();
    let id = bundle.bundleIdentifier()?;
    Some(id.to_string())
}

fn objc_class(name: &str) -> Option<&'static AnyClass> {
    let name = NSString::from_str(name);
    NSClassFromString(&name)
}

/// True when the private macOS 27 visibility API can be used on this machine.
/// The result is computed once: dlopen is comparatively expensive and the
/// framework does not appear or disappear while the app is running.
fn native_available() -> bool {
    *NATIVE_AVAILABLE.get_or_init(|| {
        let Ok(path) = CString::new(FRAMEWORK_PATH) else {
            return false;
        };
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            return false;
        }
        let Some(config) = objc_class(CONFIG_CLASS) else {
            return false;
        };
        let Some(assertion) = objc_class(ASSERTION_CLASS) else {
            return false;
        };
        let init_sel: Sel = sel!(initWithAllowedSystemItems:allowedBundleIdentifiers:);
        let activate_sel: Sel = sel!(activateWithConfiguration:completionHandler:);
        let invalidate_sel: Sel = sel!(invalidate);
        let can_init: bool = unsafe { msg_send![config, instancesRespondToSelector: init_sel] };
        let can_activate: bool =
            unsafe { msg_send![assertion, instancesRespondToSelector: activate_sel] };
        let can_invalidate: bool =
            unsafe { msg_send![assertion, instancesRespondToSelector: invalidate_sel] };
        can_init && can_activate && can_invalidate
    })
}

/// Template image for the boundary marker, drawn by `scripts/gen_icons.py`.
const DIVIDER_PNG: &[u8] = include_bytes!("../../../src-tauri/icons/tray/divider@2x.png");

/// Create the separator status item. Called once from Tauri's setup on the
/// main thread; a no-op if a previous call already created it.
fn ensure_separator() {
    let mut slot = SEPARATOR.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    let bar = NSStatusBar::systemStatusBar();
    let item = bar.statusItemWithLength(NSVariableStatusItemLength);
    item.setLength(EXPANDED_LENGTH);

    // A visible rule marks where the hidden zone starts. It is a template
    // image, so macOS tints it to match the other status items.
    let marker = unsafe { MainThreadMarker::new_unchecked() };
    if let Some(button) = item.button(marker) {
        let data = NSData::from_vec(DIVIDER_PNG.to_vec());
        if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
            image.setSize(NSSize::new(18.0, 18.0));
            image.setTemplate(true);
            button.setImage(Some(&image));
        }
        button.setToolTip(Some(&NSString::from_str(
            "Drag icons left of this marker to hide them when collapsed",
        )));
    }
    *slot = Some(HeldStatusItem(Retained::into_raw(item)));
}

/// Whether the caller is on AppKit's main thread. Reading a status item's
/// button creates its window and must happen there — doing it from a worker
/// thread raises an Objective-C exception that aborts the process.
pub fn is_main_thread() -> bool {
    MainThreadMarker::new().is_some()
}

/// X position of the separator in AppKit points, when the length engine is in
/// use. Everything to the left of this x is pushed off-screen when collapsed,
/// so callers can refuse a collapse that would also hide Devvisor's own icon.
/// Returns `None` on the native engine, which has no separator, or when called
/// off the main thread (callers must hop to it first).
pub fn separator_frame_x() -> Option<f64> {
    let marker = MainThreadMarker::new()?;
    let slot = SEPARATOR.lock().ok()?;
    let held = slot.as_ref()?;
    let item = unsafe { Retained::from_raw(held.0)? };
    let x = item
        .button(marker)
        .and_then(|button| button.window())
        .map(|window| window.frame().origin.x as f64);
    // The slot owns the +1 retain count; reconstructing for the call must not
    // release it, or the stored pointer becomes dangling on the next read.
    std::mem::forget(item);
    x
}

/// Current width of the separator status item, in AppKit points. The
/// WindowServer can reset an inflated length while the machine sleeps, sliding
/// the hidden icons back into view; callers compare this against
/// `COLLAPSED_LENGTH` to notice such a wake without a notification.
/// `None` on the native engine, which has no separator, or when called off the
/// main thread (callers must hop to it first).
pub fn separator_length() -> Option<f64> {
    // The marker is not passed on, but reading a status item must still
    // happen on AppKit's main thread, so its absence short-circuits to `None`.
    let _marker = MainThreadMarker::new()?;
    let slot = SEPARATOR.lock().ok()?;
    let held = slot.as_ref()?;
    let item = unsafe { Retained::from_raw(held.0)? };
    let length = item.length();
    // The slot owns the +1 retain count; reconstructing for the call must not
    // release it, or the stored pointer becomes dangling on the next read.
    std::mem::forget(item);
    Some(length)
}

/// Build the list of bundle ids that should stay visible when the bar is
/// collapsed: everything currently running except the ones the user hid, plus
/// our own app. System items (clock, Wi-Fi, Control Center, …) are addressed by
/// numeric id instead and are all allowed.
fn allowed_bundles(hidden: &[String]) -> Vec<String> {
    let mut ids: Vec<String> = list_apps()
        .into_iter()
        .map(|app| app.bundle_id)
        .filter(|id| !hidden.iter().any(|hidden| hidden.eq_ignore_ascii_case(id)))
        .collect();
    if let Some(own) = own_bundle_id() {
        if !ids.iter().any(|id| id.eq_ignore_ascii_case(&own)) {
            ids.push(own);
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

/// Hold the native visibility restriction. The framework calls our completion
/// block on its own queue, so this waits briefly for the answer and updates
/// the stored assertion (and the collapsed flag) before returning.
fn activate_native(hidden: &[String]) -> Result<(), String> {
    let Some(config_class) = objc_class(CONFIG_CLASS) else {
        return Err("MenuBarClientCore configuration class is unavailable".into());
    };
    let Some(assertion_class) = objc_class(ASSERTION_CLASS) else {
        return Err("MenuBarClientCore assertion class is unavailable".into());
    };

    let system_items: Retained<NSArray<NSNumber>> =
        NSArray::from_retained_slice(&(0..64).map(NSNumber::new_i32).collect::<Vec<_>>());
    let bundle_strings: Vec<Retained<NSString>> =
        allowed_bundles(hidden).into_iter().map(|id| NSString::from_str(&id)).collect();
    let bundles: Retained<NSArray<NSString>> = NSArray::from_retained_slice(&bundle_strings);

    let config_ptr: *mut AnyObject = unsafe {
        let raw: *mut AnyObject = msg_send![config_class, alloc];
        msg_send![
            raw,
            initWithAllowedSystemItems: &*system_items,
            allowedBundleIdentifiers: &*bundles
        ]
    };
    let Some(config) = (unsafe { Retained::from_raw(config_ptr) }) else {
        return Err("Could not build the menu-bar visibility configuration".into());
    };

    let assertion_ptr: *mut AnyObject = unsafe {
        let raw: *mut AnyObject = msg_send![assertion_class, alloc];
        msg_send![raw, init]
    };
    let Some(assertion) = (unsafe { Retained::from_raw(assertion_ptr) }) else {
        return Err("Could not create the menu-bar visibility assertion".into());
    };

    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let block = RcBlock::new(move |error: Option<&NSObject>| {
        let _ = tx.send(error.is_none());
    });
    let result: () = unsafe {
        msg_send![
            &*assertion,
            activateWithConfiguration: &*config,
            completionHandler: &*block
        ]
    };
    let _ = result;

    let ok = rx.recv_timeout(Duration::from_secs(4)).unwrap_or(false);
    if !ok {
        // Fail open: a lost or late answer must never leave icons hidden with
        // no way back. Invalidate the object we created in case it did take.
        unsafe {
            let _: () = msg_send![&*assertion, invalidate];
        }
        COLLAPSED.store(false, Ordering::SeqCst);
        return Err("macOS did not confirm the menu-bar visibility change".into());
    }

    if let Ok(mut slot) = ASSERTION.lock() {
        // Replace the previous assertion only after the new one is confirmed.
        if let Some(old) = slot.take() {
            let old = unsafe { Retained::from_raw(old.0) };
            if let Some(old) = old {
                unsafe {
                    let _: () = msg_send![&*old, invalidate];
                }
            }
        }
        *slot = Some(HeldObject(Retained::into_raw(assertion)));
    }
    Ok(())
}

/// Drop the native restriction, revealing every icon again.
fn deactivate_native() {
    let held = ASSERTION.lock().ok().and_then(|mut slot| slot.take());
    if let Some(held) = held {
        let assertion = unsafe { Retained::from_raw(held.0) };
        if let Some(assertion) = assertion {
            unsafe {
                let _: () = msg_send![&*assertion, invalidate];
            }
        }
    }
}

/// Install the app-level reaction to a system wake. Must be called before a
/// notification can arrive, so from `prepare`. The callback is invoked on
/// whatever thread the notification is posted on, so it must return quickly —
/// the app layer hops to its own thread for the blocking re-apply.
pub fn set_wake_callback(callback: crate::WakeCallback) {
    if let Ok(mut slot) = WAKE_HOOK.lock() {
        *slot = Some(callback);
    }
}

/// Run the installed wake hook. A panic must not unwind through the
/// Objective-C block boundary, which would abort the process, so it is caught.
fn fire_wake_hook() {
    // The hook is called while the mutex is held: it only clones an app
    // handle and spawns a thread, so it returns immediately. The caught
    // panic never reaches the guard, so the mutex is not poisoned.
    let Ok(slot) = WAKE_HOOK.lock() else { return };
    let Some(hook) = slot.as_ref() else { return };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(hook.as_ref()));
}

/// Observe the notifications that follow a system wake or a new login
/// session. Both engines lose the hidden state across those transitions: the
/// assessment-mode assertion is released while the machine sleeps, and the
/// WindowServer rebuilds the status items — resetting an inflated separator
/// length — on the way back up.
fn install_wake_observer() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let center = NSNotificationCenter::defaultCenter();
    let names = [
        // Extern statics of the Objective-C runtime; reading them is safe.
        unsafe { NSWorkspaceDidWakeNotification },
        unsafe { NSWorkspaceScreensDidWakeNotification },
        unsafe { NSWorkspaceSessionDidBecomeActiveNotification },
    ];
    for name in names {
        let block = RcBlock::new(|_notification: NonNull<NSNotification>| {
            fire_wake_hook();
        });
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        // A queue of `None` runs the block on the posting thread; the hook
        // only reads a mutex and spawns a thread, so that is safe everywhere.
        if let Ok(mut slot) = WAKE_OBSERVERS.lock() {
            slot.push(HeldObserver(Retained::into_raw(observer)));
        }
    }
}

/// Called once from Tauri's setup (main thread) so the separator exists before
/// any command can ask to collapse the bar, and so the wake observers are in
/// place before the user can turn hiding on.
pub fn prepare() {
    install_wake_observer();
    if native_available() {
        // The native engine does not use a separator; macOS would still hold a
        // gap for one, so there is nothing to create.
        return;
    }
    ensure_separator();
}

pub fn status(_hidden_bundles: &[String]) -> MenuBarStatus {
    let native = native_available();
    let mode = if native { "native" } else { "length" };
    let detail = if native {
        "Uses macOS's native menu-bar visibility API. Choose which apps to hide below; no permission needed."
    } else {
        "Widens a separator until the icons to its left move off-screen. New icons appear on the hidden side."
    };
    MenuBarStatus {
        supported: true,
        mode: mode.into(),
        active: true,
        collapsed: COLLAPSED.load(Ordering::SeqCst),
        detail: detail.into(),
    }
}

/// Running apps with a bundle identifier, sorted by display name. This is the
/// catalog the Settings UI offers to hide.
pub fn list_apps() -> Vec<MenuBarApp> {
    let mut apps = Vec::new();
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    for app in running.iter() {
        let Some(id) = app.bundleIdentifier() else { continue };
        let bundle_id = id.to_string();
        if bundle_id.is_empty() {
            continue;
        }
        let name = app
            .localizedName()
            .map(|name| name.to_string())
            .unwrap_or_else(|| bundle_id.clone());
        apps.push(MenuBarApp { bundle_id, name });
    }
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.bundle_id.cmp(&b.bundle_id))
    });
    apps.dedup_by(|a, b| a.bundle_id == b.bundle_id);
    apps
}

pub fn set_collapsed(collapsed: bool, hidden_bundles: &[String]) -> Result<(), String> {
    if native_available() {
        if collapsed {
            activate_native(hidden_bundles)?;
        } else {
            deactivate_native();
        }
    } else {
        let length = if collapsed { COLLAPSED_LENGTH } else { EXPANDED_LENGTH };
        let mut slot = SEPARATOR.lock().unwrap_or_else(|e| e.into_inner());
        let Some(held) = slot.as_ref() else {
            return Err("Menu bar separator is not available".into());
        };
        let item = unsafe { Retained::from_raw(held.0) };
        let Some(item) = item else {
            return Err("Menu bar separator is not available".into());
        };
        item.setLength(length);
        // Put it back in the slot; `Retained::into_raw` keeps the same +1 count.
        *slot = Some(HeldStatusItem(Retained::into_raw(item)));
    }
    COLLAPSED.store(collapsed, Ordering::SeqCst);
    Ok(())
}
