//! Commands are admitted synchronously. A single worker owns an in-flight
//! start/stop, including interruption while the device is still opening.
use super::shortcuts::Press;
use std::time::Instant;

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Phase {
    #[default]
    Idle,
    Starting,
    Recording,
    Stopping,
    Cancelling,
    Ready,
    Delivering,
}

#[derive(Clone, Debug)]
pub(super) enum Job {
    Busy,
    Start(Press),
    Stop(Press),
    Cancel,
}

#[derive(Default)]
pub(super) struct Session {
    pub id: u64,
    pub phase: Phase,
    pub scene: String,
    pub stopped: Option<Instant>,
    queued_stop: Option<Press>,
}

impl Session {
    pub fn toggle(&mut self, press: Press) -> Option<Job> {
        match self.phase {
            Phase::Idle => {
                self.id += 1;
                self.scene = press.scene.clone();
                self.phase = Phase::Starting;
                Some(Job::Start(press))
            }
            Phase::Starting => {
                // A slow device must not swallow a deliberate stop or cause
                // a second open. The first stop wins until the worker replies.
                self.queued_stop.get_or_insert(press);
                None
            }
            Phase::Recording => {
                // The stop shortcut selects the final editing mode, including raw.
                self.scene = press.scene.clone();
                self.stopped = Some(press.down);
                self.phase = Phase::Stopping;
                Some(Job::Stop(press))
            }
            _ => None,
        }
    }

    pub fn cancel(&mut self) -> (bool, Option<Job>) {
        let run = match self.phase {
            Phase::Starting | Phase::Stopping => false,
            Phase::Recording | Phase::Ready => true,
            _ => return (false, None),
        };
        self.phase = Phase::Cancelling;
        self.queued_stop = None;
        (true, run.then_some(Job::Cancel))
    }

    pub fn retry_allowed(&self) -> bool {
        self.phase == Phase::Starting && self.queued_stop.is_none()
    }

    pub fn started(&mut self) -> Option<Job> {
        if self.phase == Phase::Cancelling {
            return Some(Job::Cancel);
        }
        self.phase = Phase::Recording;
        self.queued_stop.take().and_then(|press| self.toggle(press))
    }

    pub fn stopped(&mut self) -> Option<Job> {
        if self.phase == Phase::Cancelling {
            return Some(Job::Cancel);
        }
        self.phase = Phase::Ready;
        None
    }

    pub fn claim(&mut self, id: u64) -> bool {
        if self.id != id || self.phase != Phase::Ready {
            return false;
        }
        self.phase = Phase::Delivering;
        true
    }

    pub fn finish(&mut self, id: u64) -> bool {
        if self.id != id || self.phase != Phase::Delivering {
            return false;
        }
        self.reset();
        true
    }

    pub fn reset(&mut self) {
        *self = Self {
            id: self.id,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(scene: &str) -> Press {
        Press {
            scene: scene.into(),
            down: Instant::now(),
        }
    }
    #[test]
    fn slow_start_queues_one_stop_and_preserves_its_scene() {
        let mut s = Session::default();
        assert!(matches!(s.toggle(press("polish")), Some(Job::Start(_))));
        assert!(s.toggle(press("raw")).is_none());
        assert!(s.toggle(press("other")).is_none());
        assert!(!s.retry_allowed());
        assert!(matches!(s.started(), Some(Job::Stop(_))));
        assert_eq!(s.scene, "raw");
        assert!(s.toggle(press("again")).is_none());
        assert!(s.stopped().is_none());
        let id = s.id;
        assert!(s.claim(id));
        assert!(!s.claim(id));
        assert!(s.toggle(press("blocked")).is_none());
        assert!(s.finish(id));
        assert!(s.toggle(press("next")).is_some());
        assert!(!s.finish(id));
        assert_eq!(s.phase, Phase::Starting);
    }

    #[test]
    fn escape_during_device_open_or_flush_never_delivers() {
        for during_open in [true, false] {
            let mut s = Session::default();
            s.toggle(press("A"));
            if !during_open {
                s.started();
            }
            s.toggle(press("B"));
            let (handled, work) = s.cancel();
            assert!(handled && work.is_none());
            assert!(!s.retry_allowed());
            let next = if during_open {
                s.started()
            } else {
                s.stopped()
            };
            assert!(matches!(next, Some(Job::Cancel)));
            assert!(!s.claim(s.id));
            s.reset();
            assert!(!s.cancel().0);
        }
    }

    #[test]
    fn escape_cancels_active_or_unclaimed_session_only() {
        for ready in [true, false] {
            let mut s = Session::default();
            s.toggle(press("A"));
            s.started();
            if ready {
                s.toggle(press("A"));
                s.stopped();
            }
            assert!(matches!(s.cancel(), (true, Some(Job::Cancel))));
            assert!(!s.cancel().0);
            assert!(!s.claim(s.id));
        }
    }

    #[test]
    fn stale_completion_cannot_unlock_a_new_delivery() {
        let mut s = Session::default();
        s.toggle(press("A"));
        let old = s.id;
        s.reset();
        s.toggle(press("B"));
        s.started();
        s.toggle(press("B"));
        s.stopped();
        assert!(!s.claim(old));
        assert!(s.claim(s.id));
        assert!(!s.finish(old));
        assert_eq!(s.phase, Phase::Delivering);
    }
}
