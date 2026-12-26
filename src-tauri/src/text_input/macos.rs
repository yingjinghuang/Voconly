//! Keep the original focused AX element, including remotely hosted views.
//! Resolve focus through its foreground application, with a system fallback.
use super::{macos_delivery::{self, PasteAccess}, macos_focus::{self, FocusAccess, Target}, InputOutcome};
use arboard::Clipboard;
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{CGEvent, CGEventFlags},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use objc::{class, msg_send, sel, sel_impl, runtime::Object};
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, key: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, key: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementGetPid(element: CFTypeRef, pid: *mut i32) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn CGEventSourceFlagsState(state: i32) -> u64;
}

#[derive(PartialEq)]
pub struct InputTarget(Target<CFType>);

// SAFETY: AXUIElement is an owned opaque reference, not an AppKit UI object.
// It moves to one worker, which performs AX messages and equality checks.
unsafe impl Send for InputTarget {}

fn ax_error(stage: &str, code: i32) -> String {
    format!("{stage} ax_error={code}")
}

fn focused(element: &CFType, stage: &str) -> Result<CFType, String> {
    let key = CFString::new("AXFocusedUIElement");
    let mut value = std::ptr::null();
    // SAFETY: each successful Copy transfers an owned reference; its type is
    // checked before passing it to another AX function. No field text is read.
    unsafe {
        AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), 0.3);
        let code = AXUIElementCopyAttributeValue(element.as_CFTypeRef(), key.as_concrete_TypeRef(), &mut value);
        if code != 0 { return Err(ax_error(stage, code)); }
        if value.is_null() { return Err(format!("{stage} null_element")); }
        let value = CFType::wrap_under_create_rule(value);
        if value.type_of() != AXUIElementGetTypeID() {
            return Err(format!("{stage} invalid_element_type"));
        }
        Ok(value)
    }
}

fn application(pid: i32) -> Result<CFType, String> {
    unsafe {
        let raw = AXUIElementCreateApplication(pid);
        if raw.is_null() { return Err("ax_application_unavailable".into()); }
        let app = CFType::wrap_under_create_rule(raw);
        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.3);
        Ok(app)
    }
}

struct NativeFocus;
impl FocusAccess for NativeFocus {
    type Element = CFType;

    fn foreground_pid(&mut self) -> Result<i32, String> {
        // NSWorkspace is independent of the target application's AX tree.
        // Keep autoreleased objects local to this worker and return only a PID.
        let pid: i32 = unsafe {
            let pool: *mut Object = msg_send![class!(NSAutoreleasePool), new];
            let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
            let app: *mut Object = msg_send![workspace, frontmostApplication];
            let pid = if app.is_null() { 0 } else { msg_send![app, processIdentifier] };
            let _: () = msg_send![pool, drain];
            pid
        };
        if pid > 0 { Ok(pid) } else { Err("no_foreground_application".into()) }
    }

    fn application_focus(&mut self, pid: i32) -> Result<CFType, String> {
        // The application owns this focus relationship even when the element's
        // AX server is a WebKit/helper process. Paste goes to the foreground app.
        let app = application(pid)?;
        let element = focused(&app, "application_focus")?;
        if element == app { return Err("application_focus_is_application".into()); }
        Ok(element)
    }

    fn system_focus(&mut self) -> Result<Target<CFType>, String> {
        unsafe {
            let raw = AXUIElementCreateSystemWide();
            if raw.is_null() { return Err("ax_system_unavailable".into()); }
            let system = CFType::wrap_under_create_rule(raw);
            let element = focused(&system, "system_focus")?;
            let mut pid = 0;
            let code = AXUIElementGetPid(element.as_CFTypeRef(), &mut pid);
            if code != 0 { return Err(ax_error("system_focus_pid", code)); }
            Ok(Target { pid, element })
        }
    }

    fn enable_accessibility(&mut self, pid: i32) {
        let Ok(app) = application(pid) else { return };
        // Ask only the original app to expose a lazy accessibility tree. These
        // attributes are optional; unsupported setters simply return an error.
        // Electron documents AXManualAccessibility; some other clients expose
        // AXEnhancedUserInterface. Neither attribute is assumed to exist.
        for name in ["AXManualAccessibility", "AXEnhancedUserInterface"] {
            if self.foreground_pid() != Ok(pid) { return; }
            let key = CFString::new(name);
            let code = unsafe {
                AXUIElementSetAttributeValue(app.as_CFTypeRef(), key.as_concrete_TypeRef(), CFBoolean::true_value().as_CFTypeRef())
            };
            log::info!("[InputTarget] enable_attribute={name} pid={pid} ax_error={code}");
        }
    }

    fn pause(&mut self) { std::thread::sleep(Duration::from_millis(40)); }
}

impl InputTarget {
    pub fn capture() -> Result<Self, String> { Self::capture_with_retry(true) }

    fn capture_with_retry(prepare: bool) -> Result<Self, String> {
        if !crate::permissions::ax_is_trusted(false) {
            return Err("ACCESSIBILITY_DENIED".into());
        }
        macos_focus::capture(&mut NativeFocus, std::process::id() as i32, prepare).map(Self)
    }
}

fn paste_event(down: bool) -> Result<CGEvent, String> {
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| "event_source")?;
    let event = CGEvent::new_keyboard_event(source, 9, down).map_err(|_| "paste_event")?;
    event.set_flags(CGEventFlags::CGEventFlagCommand);
    Ok(event)
}

struct NativePaste {
    board: Option<Clipboard>,
    target: Result<InputTarget, String>,
    events: Option<(CGEvent, CGEvent)>,
}

impl PasteAccess for NativePaste {
    fn copy(&mut self, text: &str) -> Result<(), String> {
        let mut board = Clipboard::new().map_err(|_| "clipboard_open")?;
        board.set_text(text).map_err(|_| "clipboard_write")?;
        self.board = Some(board);
        Ok(())
    }

    fn clipboard_matches(&mut self, text: &str) -> bool {
        self.board.as_mut().and_then(|b| b.get_text().ok()).as_deref() == Some(text)
    }

    fn check_target(&mut self) -> Result<(), String> {
        if !crate::permissions::ax_is_trusted(false) { return Err("ACCESSIBILITY_DENIED".into()); }
        let target = self.target.as_ref().map_err(Clone::clone)?;
        let now = InputTarget::capture_with_retry(false)?;
        if &now == target { Ok(()) } else { Err("focus_changed".into()) }
    }

    fn prepare_events(&mut self) -> Result<(), String> {
        // A stop shortcut may still be held. Do not mix it with synthetic Cmd+V.
        let modifiers = CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagControl
            | CGEventFlags::CGEventFlagAlternate | CGEventFlags::CGEventFlagShift;
        let deadline = Instant::now() + Duration::from_millis(500);
        while unsafe { CGEventSourceFlagsState(1) } & modifiers.bits() != 0 {
            if Instant::now() >= deadline { return Err("modifiers_still_pressed".into()); }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.events = Some((paste_event(true)?, paste_event(false)?));
        Ok(())
    }

    fn post_events(&mut self) {
        let target = self.target.as_ref().expect("target checked before submission");
        let (down, up) = self.events.take().expect("events prepared before submission");
        down.post_to_pid(target.0.pid);
        up.post_to_pid(target.0.pid);
    }
}

pub fn insert_text(text: &str, target: Option<InputTarget>, require_original: bool) -> Result<InputOutcome, String> {
    let target = match target {
        Some(target) => Ok(target),
        None if require_original => Err("missing_recording_target".into()),
        None => InputTarget::capture(),
    };
    let mut access = NativePaste { board: None, target, events: None };
    let outcome = macos_delivery::deliver(&mut access, text);
    log::info!("[text_input] status={:?} method={} reason={:?} clipboard_available={}",
        outcome.status, outcome.method, outcome.reason, outcome.clipboard_available);
    Ok(outcome)
}
