//! Keep the focused Accessibility element with its recording. The same app can
//! have several documents open. A PID alone is not enough to resume a paste.
use super::{InputOutcome, InputStatus};
use arboard::Clipboard;
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{CGEvent, CGEventFlags},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use std::time::Duration;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        key: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementGetPid(element: CFTypeRef, pid: *mut i32) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
}

#[derive(PartialEq)]
pub struct InputTarget {
    pid: i32,
    focused: CFType,
}

// SAFETY: focused is an owned, immutable AXUIElement reference, never a UI
// object. It moves to a single worker, which only compares and releases it.
unsafe impl Send for InputTarget {}

impl InputTarget {
    pub fn capture() -> Result<Self, String> {
        if !crate::permissions::ax_is_trusted(false) {
            return Err("ACCESSIBILITY_DENIED".into());
        }
        let key = CFString::new("AXFocusedUIElement");
        let mut focused = std::ptr::null();
        let mut pid = 0;
        // SAFETY: Create and Copy each transfer one retain. Only the focused
        // element identity is read, never the text or selection in that field.
        unsafe {
            let raw = AXUIElementCreateSystemWide();
            if raw.is_null() {
                return Err("ax_unavailable".into());
            }
            let system = CFType::wrap_under_create_rule(raw);
            AXUIElementSetMessagingTimeout(system.as_CFTypeRef(), 0.3);
            if AXUIElementCopyAttributeValue(
                system.as_CFTypeRef(),
                key.as_concrete_TypeRef(),
                &mut focused,
            ) != 0
                || focused.is_null()
            {
                return Err("no_focused_element".into());
            }
            let focused = CFType::wrap_under_create_rule(focused);
            if AXUIElementGetPid(focused.as_CFTypeRef(), &mut pid) != 0
                || pid <= 0
                || pid as u32 == std::process::id()
            {
                return Err("no_external_target".into());
            }
            Ok(Self { pid, focused })
        }
    }
}

fn paste_event(down: bool) -> Result<CGEvent, String> {
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| "event_source")?;
    let event = CGEvent::new_keyboard_event(source, 9, down).map_err(|_| "paste_event")?;
    event.set_flags(CGEventFlags::CGEventFlagCommand);
    Ok(event)
}

pub fn insert_text(
    text: &str,
    target: Option<InputTarget>,
    require_original: bool,
) -> Result<InputOutcome, String> {
    let skipped = |reason: &str| {
        InputOutcome::new(
            InputStatus::NotSubmitted,
            "none",
            Some(reason.into()),
            false,
        )
    };
    if !crate::permissions::ax_is_trusted(false) {
        let mut board = Clipboard::new().map_err(|_| "clipboard_open")?;
        board.set_text(text).map_err(|_| "clipboard_write")?;
        return Ok(InputOutcome::new(
            InputStatus::NotSubmitted,
            "clipboard",
            Some("ACCESSIBILITY_DENIED".into()),
            true,
        ));
    }
    let Some(target) = target.or_else(|| {
        if require_original {
            None
        } else {
            InputTarget::capture().ok()
        }
    }) else {
        return Ok(skipped("missing_recording_target"));
    };
    if InputTarget::capture().ok().as_ref() != Some(&target) {
        return Ok(skipped("focus_changed"));
    }
    let down = paste_event(true)?;
    let up = paste_event(false)?;
    let mut board = Clipboard::new().map_err(|_| "clipboard_open")?;
    let previous = board.get_text().ok();
    board.set_text(text).map_err(|_| "clipboard_write")?;
    // Re-check after clipboard access, then send only to the original process.
    // Avoid holding a hardware modifier or blocking the main dispatch queue.
    let still_focused = InputTarget::capture().ok().as_ref() == Some(&target);
    if still_focused {
        down.post_to_pid(target.pid);
        up.post_to_pid(target.pid);
        std::thread::sleep(Duration::from_millis(300));
    }
    if board.get_text().ok().as_deref() == Some(text) {
        if let Some(old) = previous {
            let _ = board.set_text(old);
        } else {
            let _ = board.clear();
        }
    }
    Ok(if still_focused {
        InputOutcome::new(InputStatus::Submitted, "cmd_v", None, false)
    } else {
        skipped("focus_changed")
    })
}
