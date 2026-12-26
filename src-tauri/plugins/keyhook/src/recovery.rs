//! Only transient OS timeouts are retried. Permission/user stops stay stopped.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    Timeout,
    UserDisabled,
    CreateFailed,
    RunLoopFailed,
    Stopped,
}

#[derive(Default)]
pub(crate) struct Recovery {
    window: Option<Instant>,
    retries: u8,
}

impl Recovery {
    pub fn retry(&mut self, reason: Exit, stopped: bool, now: Instant) -> bool {
        if stopped || reason != Exit::Timeout { return false; }
        if self.window.map_or(true, |start| now.saturating_duration_since(start) >= Duration::from_secs(30)) {
            self.window = Some(now);
            self.retries = 0;
        }
        if self.retries >= 3 { return false; }
        self.retries += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_timeout_recovers_without_user_restart() {
        assert!(Recovery::default().retry(Exit::Timeout, false, Instant::now()));
    }

    #[test]
    fn repeated_timeouts_are_bounded_and_stable_listening_resets_budget() {
        let mut r = Recovery::default();
        let now = Instant::now();
        for _ in 0..3 { assert!(r.retry(Exit::Timeout, false, now)); }
        assert!(!r.retry(Exit::Timeout, false, now));
        assert!(r.retry(Exit::Timeout, false, now + Duration::from_secs(30)));
    }

    #[test]
    fn permissions_user_disable_and_explicit_stop_never_retry() {
        for reason in [Exit::UserDisabled, Exit::CreateFailed, Exit::RunLoopFailed, Exit::Stopped] {
            assert!(!Recovery::default().retry(reason, false, Instant::now()));
        }
        assert!(!Recovery::default().retry(Exit::Timeout, true, Instant::now()));
    }
}
