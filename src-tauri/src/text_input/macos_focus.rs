//! Capture through the foreground application first. Some native/remote views
//! expose focus there even when the system-wide focused element is unavailable.
//! An application can own a focused view hosted by a different process.

#[derive(Debug, PartialEq)]
pub(super) struct Target<E> {
    pub pid: i32,
    pub element: E,
}

pub(super) trait FocusAccess {
    type Element;
    fn foreground_pid(&mut self) -> Result<i32, String>;
    fn application_focus(&mut self, pid: i32) -> Result<Self::Element, String>;
    fn system_focus(&mut self) -> Result<Target<Self::Element>, String>;
    fn enable_accessibility(&mut self, pid: i32);
    fn pause(&mut self);
}

pub(super) fn capture<A: FocusAccess>(
    access: &mut A,
    own_pid: i32,
    prepare: bool,
) -> Result<Target<A::Element>, String> {
    let pid = access.foreground_pid()?;
    if pid <= 0 || pid == own_pid {
        return Err("no_external_target".into());
    }
    let mut reason = String::new();
    for attempt in 0..if prepare { 3 } else { 1 } {
        if access.foreground_pid()? != pid {
            return Err("foreground_changed_during_capture".into());
        }
        let focused = match access.application_focus(pid) {
            Ok(element) => Ok(Target { pid, element }),
            Err(app_error) => match access.system_focus() {
                Ok(target) if target.pid == pid => Ok(target),
                Ok(_) => Err(format!("{app_error}; system_focus_pid_mismatch")),
                Err(system_error) => Err(format!("{app_error}; {system_error}")),
            },
        };
        if access.foreground_pid()? != pid {
            return Err("foreground_changed_during_capture".into());
        }
        match focused {
            Ok(target) => return Ok(target),
            Err(error) => reason = error,
        }
        if !prepare || attempt == 2 {
            break;
        }
        if attempt == 0 {
            access.enable_accessibility(pid);
        }
        access.pause();
    }
    Err(format!("focus_unavailable pid={pid}: {reason}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Fake {
        foreground: VecDeque<i32>,
        app: VecDeque<Result<u32, String>>,
        system: VecDeque<Result<Target<u32>, String>>,
        enables: usize,
        pauses: usize,
    }

    impl Default for Fake {
        fn default() -> Self {
            Self {
                foreground: VecDeque::from([42]),
                app: VecDeque::new(),
                system: VecDeque::new(),
                enables: 0,
                pauses: 0,
            }
        }
    }

    impl FocusAccess for Fake {
        type Element = u32;
        fn foreground_pid(&mut self) -> Result<i32, String> {
            Ok(if self.foreground.len() > 1 {
                self.foreground.pop_front().unwrap()
            } else {
                self.foreground[0]
            })
        }
        fn application_focus(&mut self, _pid: i32) -> Result<u32, String> {
            self.app.pop_front().unwrap_or_else(|| Err("application_focus ax_error=-25212".into()))
        }
        fn system_focus(&mut self) -> Result<Target<u32>, String> {
            self.system.pop_front().unwrap_or_else(|| Err("system_focus ax_error=-25205".into()))
        }
        fn enable_accessibility(&mut self, _pid: i32) { self.enables += 1; }
        fn pause(&mut self) { self.pauses += 1; }
    }

    #[test]
    fn application_focus_works_without_system_focus() {
        let mut a = Fake { app: VecDeque::from([Ok(7)]), ..Default::default() };
        assert_eq!(capture(&mut a, 1, true).unwrap(), Target { pid: 42, element: 7 });
        assert_eq!((a.enables, a.pauses), (0, 0));
    }

    #[test]
    fn system_focus_is_a_fallback_for_the_same_app() {
        let mut a = Fake { system: VecDeque::from([Ok(Target { pid: 42, element: 8 })]), ..Default::default() };
        assert_eq!(capture(&mut a, 1, true).unwrap().element, 8);
    }

    #[test]
    fn lazy_accessibility_can_recover_at_recording_start() {
        let mut a = Fake { app: VecDeque::from([Err("not_ready".into()), Ok(9)]), ..Default::default() };
        assert_eq!(capture(&mut a, 1, true).unwrap().element, 9);
        assert_eq!((a.enables, a.pauses), (1, 1));
    }

    #[test]
    fn capture_does_not_follow_the_user_into_another_app() {
        let mut a = Fake {
            foreground: VecDeque::from([42, 42, 43]),
            app: VecDeque::from([Ok(7)]),
            ..Default::default()
        };
        assert_eq!(capture(&mut a, 1, true).unwrap_err(), "foreground_changed_during_capture");
        assert_eq!(a.enables, 0);
    }

    #[test]
    fn rejects_stale_system_focus_and_preserves_ax_error() {
        let mut a = Fake { system: VecDeque::from([Ok(Target { pid: 99, element: 7 })]), ..Default::default() };
        let reason = capture(&mut a, 1, false).unwrap_err();
        assert!(reason.contains("ax_error=-25212"));
        assert!(reason.contains("system_focus_pid_mismatch"));
        assert_eq!((a.enables, a.pauses), (0, 0));
    }

    #[test]
    fn retry_is_bounded_and_never_uses_just_a_pid() {
        let mut a = Fake::default();
        let reason = capture(&mut a, 1, true).unwrap_err();
        assert!(reason.contains("application_focus ax_error=-25212"));
        assert!(reason.contains("system_focus ax_error=-25205"));
        assert_eq!((a.enables, a.pauses), (1, 2));
    }

    #[test]
    fn never_targets_voconly_itself() {
        let mut a = Fake::default();
        assert_eq!(capture(&mut a, 42, true).unwrap_err(), "no_external_target");
        assert_eq!(a.enables, 0);
    }

    #[test]
    fn verification_does_not_wait_for_a_later_input_field() {
        let mut a = Fake { app: VecDeque::from([Err("not_ready".into()), Ok(99)]), ..Default::default() };
        assert!(capture(&mut a, 1, false).is_err());
        assert_eq!((a.enables, a.pauses), (0, 0));
        assert_eq!(a.app.front(), Some(&Ok(99)));
    }
}
