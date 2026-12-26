use super::{InputOutcome, InputStatus};

pub(super) trait PasteAccess {
    fn copy(&mut self, text: &str) -> Result<(), String>;
    fn clipboard_matches(&mut self, text: &str) -> bool;
    fn check_target(&mut self) -> Result<(), String>;
    fn prepare_events(&mut self) -> Result<(), String>;
    fn post_events(&mut self);
}

/// Copy even when automatic delivery is unavailable. Never restore an older
/// clipboard after a timer: slow targets may not have read our text yet.
pub(super) fn deliver(access: &mut impl PasteAccess, text: &str) -> InputOutcome {
    let skipped = |reason, clipboard| InputOutcome::new(
        InputStatus::NotSubmitted, "clipboard", Some(reason), clipboard,
    );
    if let Err(reason) = access.copy(text) {
        return skipped(reason, false);
    }
    if let Err(reason) = access.check_target().and_then(|_| access.prepare_events()) {
        return skipped(reason, access.clipboard_matches(text));
    }
    // Re-check the element after preparing input events. No focus activation,
    // field substitution or automatic retry is allowed at this boundary.
    if let Err(reason) = access.check_target() {
        return skipped(reason, access.clipboard_matches(text));
    }
    if !access.clipboard_matches(text) {
        return skipped("clipboard_changed".into(), false);
    }
    access.post_events();
    // CGEvent submission has no acknowledgement from the editor.
    InputOutcome::new(InputStatus::Submitted, "cmd_v", None, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        copied: Option<String>,
        checks: VecDeque<Result<(), String>>,
        copy_error: bool,
        event_error: bool,
        external_copy: bool,
        submitted: usize,
    }
    impl PasteAccess for Fake {
        fn copy(&mut self, text: &str) -> Result<(), String> {
            if self.copy_error { return Err("clipboard_write".into()); }
            self.copied = Some(text.into());
            Ok(())
        }
        fn clipboard_matches(&mut self, text: &str) -> bool {
            !self.external_copy && self.copied.as_deref() == Some(text)
        }
        fn check_target(&mut self) -> Result<(), String> {
            self.checks.pop_front().unwrap_or(Ok(()))
        }
        fn prepare_events(&mut self) -> Result<(), String> {
            if self.event_error { Err("paste_event".into()) } else { Ok(()) }
        }
        fn post_events(&mut self) { self.submitted += 1; }
    }

    #[test]
    fn missing_target_or_permission_keeps_manual_copy() {
        for reason in ["missing_recording_target", "ACCESSIBILITY_DENIED", "focus_changed"] {
            let mut a = Fake { checks: VecDeque::from([Err(reason.into())]), ..Default::default() };
            let result = deliver(&mut a, "测试 text");
            assert_eq!(result.status, InputStatus::NotSubmitted);
            assert_eq!(result.reason.as_deref(), Some(reason));
            assert!(result.clipboard_available);
            assert_eq!(a.copied.as_deref(), Some("测试 text"));
            assert_eq!(a.submitted, 0);
        }
    }

    #[test]
    fn focus_change_during_preparation_does_not_send() {
        let mut a = Fake { checks: VecDeque::from([Ok(()), Err("focus_changed".into())]), ..Default::default() };
        let result = deliver(&mut a, "test");
        assert_eq!(result.status, InputStatus::NotSubmitted);
        assert!(result.clipboard_available);
        assert_eq!(a.submitted, 0);
    }

    #[test]
    fn event_failure_is_not_submitted_and_copy_is_recoverable() {
        let mut a = Fake { event_error: true, ..Default::default() };
        let result = deliver(&mut a, "test");
        assert_eq!(result.status, InputStatus::NotSubmitted);
        assert!(result.clipboard_available);
        assert_eq!(a.submitted, 0);
    }

    #[test]
    fn clipboard_failure_never_pastes_old_content() {
        let mut a = Fake { copy_error: true, ..Default::default() };
        let result = deliver(&mut a, "test");
        assert_eq!(result.status, InputStatus::NotSubmitted);
        assert!(!result.clipboard_available);
        assert_eq!(a.submitted, 0);
    }

    #[test]
    fn external_clipboard_change_does_not_send_or_claim_recovery() {
        let mut a = Fake { external_copy: true, ..Default::default() };
        let result = deliver(&mut a, "test");
        assert_eq!(result.reason.as_deref(), Some("clipboard_changed"));
        assert!(!result.clipboard_available);
        assert_eq!(a.submitted, 0);
    }

    #[test]
    fn submits_once_without_claiming_confirmation_or_erasing_copy() {
        let mut a = Fake::default();
        let result = deliver(&mut a, "test");
        assert_eq!(result.status, InputStatus::Submitted);
        assert!(result.clipboard_available);
        assert_eq!(a.submitted, 1);
        assert_eq!(a.copied.as_deref(), Some("test"));
    }
}
