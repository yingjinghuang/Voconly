use crate::{emit_key_event, emit_listen_state, mac_keys, APP_HANDLE, IS_LISTENING, SHOULD_STOP};
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, EventField,
};
use crate::recovery::{Exit, Recovery};
use std::cell::Cell;
use std::sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Mutex, OnceLock};
use std::time::{Duration, Instant};

type Filter = fn(&tauri::AppHandle, &str, bool) -> bool;
static FILTER: OnceLock<Filter> = OnceLock::new();
static RUNLOOP: Mutex<Option<CFRunLoop>> = Mutex::new(None);
static HOOK_RUNNING: AtomicBool = AtomicBool::new(false);
static EPOCH: AtomicU64 = AtomicU64::new(0);

/// A new epoch means releases may have been lost. Consumers discard held keys.
pub fn shortcut_epoch() -> u64 { EPOCH.load(Ordering::Acquire) }

pub fn install_shortcut_filter(filter: Filter) {
    let _ = FILTER.set(filter);
}

pub fn start_hook_thread() {
    // Claim the slot before spawning. Focus changes and config updates can race.
    if HOOK_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let app = APP_HANDLE.lock().ok().and_then(|a| a.clone());
        if let Some(app) = app {
            let mut recovery = Recovery::default();
            let reason = loop {
                if SHOULD_STOP.load(Ordering::SeqCst) { break Exit::Stopped; }
                EPOCH.fetch_add(1, Ordering::AcqRel);
                let reason = listen(&app);
                IS_LISTENING.store(false, Ordering::SeqCst);
                EPOCH.fetch_add(1, Ordering::AcqRel);
                let stopped = SHOULD_STOP.load(Ordering::SeqCst);
                if !recovery.retry(reason, stopped, Instant::now()) { break reason; }
                log::warn!("[Keyhook] Event tap timed out; recovering listener");
                std::thread::sleep(Duration::from_millis(50));
            };
            IS_LISTENING.store(false, Ordering::SeqCst);
            HOOK_RUNNING.store(false, Ordering::SeqCst);
            if !SHOULD_STOP.load(Ordering::SeqCst) {
                log::warn!("[Keyhook] Listener stopped: {reason:?}");
                emit_listen_state(&app, false);
            }
        } else {
            IS_LISTENING.store(false, Ordering::SeqCst);
            HOOK_RUNNING.store(false, Ordering::SeqCst);
        }
    });
}

fn listen(app: &tauri::AppHandle) -> Exit {
    // Listen only. macOS still owns the user's key events. A disabled tap
    // may recover from a timeout, never from a user/permission stop.
    let reason = Cell::new(Exit::Stopped);
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn CGPreflightListenEventAccess() -> bool;
    }
    log::info!("[Keyhook] Starting listener: accessibility={} input_monitoring={}",
        unsafe { AXIsProcessTrusted() }, unsafe { CGPreflightListenEventAccess() });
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
                CFRunLoop::get_current().stop();
                return None;
            }
            if matches!(
                kind,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                reason.set(if matches!(kind, CGEventType::TapDisabledByTimeout) {
                    Exit::Timeout
                } else {
                    Exit::UserDisabled
                });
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
        return Exit::CreateFailed;
    };
    let Ok(source) = tap.mach_port.create_runloop_source(0) else {
        return Exit::RunLoopFailed;
    };
    let current = CFRunLoop::get_current();
    if let Ok(mut slot) = RUNLOOP.lock() {
        if SHOULD_STOP.load(Ordering::SeqCst) {
            return Exit::Stopped;
        }
        *slot = Some(CFRunLoop::get_current());
    } else {
        return Exit::RunLoopFailed;
    }
    current.add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();
    IS_LISTENING.store(true, Ordering::SeqCst);
    log::info!("[Keyhook] Listener ready, epoch={}", shortcut_epoch());
    emit_listen_state(app, true);
    CFRunLoop::run_current();
    // Remove the old source before dropping its callback or retrying on this thread.
    current.remove_source(&source, unsafe { kCFRunLoopCommonModes });
    if let Ok(mut slot) = RUNLOOP.lock() {
        *slot = None;
    }
    reason.get()
}

pub fn stop_hook_thread() {
    if let Ok(slot) = RUNLOOP.lock() {
        if let Some(current) = slot.as_ref() {
            current.stop();
        }
    }
}
