use crate::{emit_key_event, emit_listen_state, mac_keys, APP_HANDLE, IS_LISTENING, SHOULD_STOP};
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, EventField,
};
use std::sync::{atomic::Ordering, Mutex, OnceLock};

type Filter = fn(&tauri::AppHandle, &str, bool) -> bool;
static FILTER: OnceLock<Filter> = OnceLock::new();
static RUNLOOP: Mutex<Option<CFRunLoop>> = Mutex::new(None);

pub fn install_shortcut_filter(filter: Filter) {
    let _ = FILTER.set(filter);
}

pub fn start_hook_thread() {
    // Claim the slot before spawning. Focus changes and config updates can race.
    if IS_LISTENING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let app = APP_HANDLE.lock().ok().and_then(|a| a.clone());
        if let Some(app) = app {
            listen(&app);
            IS_LISTENING.store(false, Ordering::SeqCst);
            if !SHOULD_STOP.load(Ordering::SeqCst) {
                emit_listen_state(&app, false);
            }
        } else {
            IS_LISTENING.store(false, Ordering::SeqCst);
        }
    });
}

fn listen(app: &tauri::AppHandle) {
    // Listen only. macOS still owns the user's key events. A disabled tap
    // should surface a retry, never reset permissions behind the user's back.
    let Ok(tap) = CGEventTap::new(
        // Session-level shortcuts run as the signed-in user, never as root.
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::ListenOnly,
        vec![
            CGEventType::FlagsChanged,
            CGEventType::KeyDown,
            CGEventType::KeyUp,
        ],
        |_, kind, event| {
            if SHOULD_STOP.load(Ordering::SeqCst) {
                return None;
            }
            if matches!(
                kind,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                CFRunLoop::get_current().stop();
                return None;
            }
            if event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID)
                == i64::from(std::process::id())
            {
                return None;
            }
            let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
            let down = match kind {
                CGEventType::KeyDown
                    if event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT)
                        == 0 =>
                {
                    true
                }
                CGEventType::KeyUp => false,
                CGEventType::FlagsChanged => {
                    mac_keys::modifier_down(code, event.get_flags().bits())?
                }
                _ => return None,
            };
            let name = mac_keys::key(code);
            if let Some(filter) = FILTER.get() {
                filter(app, name, down);
            } else {
                emit_key_event(
                    app,
                    crate::KeyEventPayload {
                        keycode: name.to_string(),
                        raw_code: code as u32,
                        event_type: if down { "down" } else { "up" }.to_string(),
                    },
                );
            }
            None
        },
    ) else {
        return;
    };
    let Ok(source) = tap.mach_port.create_runloop_source(0) else {
        return;
    };
    let current = CFRunLoop::get_current();
    current.add_source(&source, unsafe { kCFRunLoopCommonModes });
    if let Ok(mut slot) = RUNLOOP.lock() {
        if SHOULD_STOP.load(Ordering::SeqCst) {
            return;
        }
        *slot = Some(CFRunLoop::get_current());
    }
    tap.enable();
    emit_listen_state(app, true);
    CFRunLoop::run_current();
    if let Ok(mut slot) = RUNLOOP.lock() {
        *slot = None;
    }
}

pub fn stop_hook_thread() {
    if let Ok(slot) = RUNLOOP.lock() {
        if let Some(current) = slot.as_ref() {
            current.stop();
        }
    }
}
