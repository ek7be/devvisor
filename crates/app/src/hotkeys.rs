//! Fixed global shortcuts, registered at startup.
//!
//! Tauri v2 moved its v1-era global shortcut API into a plugin. This repo keeps
//! the "no new plugin" decision, so the macOS build registers two Carbon hot
//! keys directly with `RegisterEventHotKey`; the other platforms use the
//! in-webview keyboard layer (`useHotkeys`) and gracefully skip global
//! registration. Both shortcuts are fixed in v1 — there is no UI to change them.

use tauri::AppHandle;

/// Cmd/Ctrl+Shift+D toggles the popover; Cmd/Ctrl+K opens the palette. These
/// ids are reflected in the tray menu labels and README.
pub const TOGGLE_ID: u32 = 1;
pub const PALETTE_ID: u32 = 2;

pub fn register(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    mac::register(app);

    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        // Linux and Windows have no global registration in v1. The in-app
        // shortcuts still work while a Devvisor window has focus.
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::OnceLock;

    use tauri::{AppHandle, Emitter};

    use super::{PALETTE_ID, TOGGLE_ID};
    use crate::{tray, EVENT_OPEN_PALETTE};

    type OSStatus = i32;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn RegisterEventHotKey(
            hot_key_code: u32,
            modifiers: u32,
            hot_key_id: EventHotKeyID,
            target: *mut c_void,
            options: u32,
            out_ref: *mut *mut c_void,
        ) -> OSStatus;
        fn InstallEventHandler(
            target: *mut c_void,
            handler: extern "C" fn(*mut c_void, *const c_void, *mut c_void) -> OSStatus,
            num_types: u32,
            types: *const EventTypeSpec,
            user_data: *mut c_void,
            out_ref: *mut *mut c_void,
        ) -> OSStatus;
        fn GetApplicationEventTarget() -> *mut c_void;
        fn GetEventParameter(
            event: *const c_void,
            name: u32,
            desired_type: u32,
            actual_type: *mut u32,
            buffer_size: usize,
            out_size: *mut usize,
            out_buffer: *mut c_void,
        ) -> OSStatus;
    }

    // Four-character codes from Carbon.h, written as big-endian integers.
    const EVENT_CLASS_KEYBOARD: u32 = 0x6b657962; // 'keyb'
    const EVENT_HOTKEY_PRESSED: u32 = 5;
    const EVENT_PARAM_DIRECT_OBJECT: u32 = 0x2d2d2d2d; // '----'
    const TYPE_EVENT_HOTKEY_ID: u32 = 0x68746b69; // 'htki'
    const HOTKEY_SIGNATURE: u32 = 0x44565352; // 'DVSR'

    // Carbon modifier bits and virtual key codes (ANSI US layout).
    const CMD_KEY: u32 = 1 << 8;
    const SHIFT_KEY: u32 = 1 << 9;
    const KEY_D: u32 = 0x02;
    const KEY_K: u32 = 0x28;

    // Opaque Carbon refs are raw pointers, which are !Send/!Sync. They are only
    // ever touched on the main thread during setup; the wrapper documents that.
    #[allow(dead_code)] // the pointer is deliberately kept alive, never read
    struct HotKeyRef(*mut c_void);
    unsafe impl Send for HotKeyRef {}
    unsafe impl Sync for HotKeyRef {}

    static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
    // Keep the registrations alive for the process lifetime. Dropping a hotkey
    // ref would unregister it, and raw pointers have no Drop to do that for us.
    static HOTKEYS: OnceLock<Vec<HotKeyRef>> = OnceLock::new();

    extern "C" fn on_hotkey(
        _caller: *mut c_void,
        event: *const c_void,
        _user_data: *mut c_void,
    ) -> OSStatus {
        let mut id = EventHotKeyID {
            signature: 0,
            id: 0,
        };
        let mut size = std::mem::size_of::<EventHotKeyID>();
        unsafe {
            GetEventParameter(
                event,
                EVENT_PARAM_DIRECT_OBJECT,
                TYPE_EVENT_HOTKEY_ID,
                null_mut(),
                size,
                &mut size,
                &mut id as *mut EventHotKeyID as *mut c_void,
            );
        }
        if id.signature != HOTKEY_SIGNATURE {
            return 0; // noErr
        }
        let Some(app) = APP_HANDLE.get() else {
            return 0;
        };
        match id.id {
            TOGGLE_ID => tray::toggle_popover(app),
            PALETTE_ID => {
                tray::show_popover(app);
                let _ = app.emit(EVENT_OPEN_PALETTE, ());
            }
            _ => {}
        }
        0
    }

    pub(super) fn register(app: &AppHandle) {
        let _ = APP_HANDLE.set(app.clone());
        let specs = [EventTypeSpec {
            event_class: EVENT_CLASS_KEYBOARD,
            event_kind: EVENT_HOTKEY_PRESSED,
        }];
        let mut handler: *mut c_void = null_mut();
        let status = unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(),
                on_hotkey,
                1,
                specs.as_ptr(),
                null_mut(),
                &mut handler,
            )
        };
        if status != 0 {
            eprintln!("Could not install the global hotkey handler ({status})");
            return;
        }

        let mut refs = Vec::new();
        for (id, code, modifiers) in [
            (TOGGLE_ID, KEY_D, CMD_KEY | SHIFT_KEY),
            (PALETTE_ID, KEY_K, CMD_KEY),
        ] {
            let mut hotkey: *mut c_void = null_mut();
            let status = unsafe {
                RegisterEventHotKey(
                    code,
                    modifiers,
                    EventHotKeyID {
                        signature: HOTKEY_SIGNATURE,
                        id,
                    },
                    GetApplicationEventTarget(),
                    0,
                    &mut hotkey,
                )
            };
            if status == 0 {
                refs.push(HotKeyRef(hotkey));
            } else {
                eprintln!("Could not register global shortcut {id} ({status})");
            }
        }
        let _ = HOTKEYS.set(refs);
    }
}
