//! Only the caller that changes an empty queue to running may drain it.
//! All transitions happen under the same controller lock as shortcut admission.
use std::collections::VecDeque;

pub(super) const LIMIT: usize = 4;
pub(super) struct Fifo<T> {
    waiting: VecDeque<(u64, T)>,
    active: Option<u64>,
}

impl<T> Default for Fifo<T> {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            active: None,
        }
    }
}

impl<T> Fifo<T> {
    pub fn full(&self) -> bool {
        self.waiting.len() + usize::from(self.active.is_some()) >= LIMIT
    }

    // One recorder, one producer. Capacity is reserved when capture begins.
    pub fn push(&mut self, id: u64, job: T) -> Option<(u64, T)> {
        debug_assert!(!self.full());
        if self.active.is_some() {
            self.waiting.push_back((id, job));
            return None;
        }
        self.active = Some(id);
        Some((id, job))
    }

    pub fn finish(&mut self, id: u64) -> Option<(u64, T)> {
        if self.active != Some(id) {
            return None;
        }
        let next = self.waiting.pop_front();
        self.active = next.as_ref().map(|(id, _)| *id);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{
        session::{Job, Session},
        shortcuts::Press,
    };
    use std::time::Instant;

    #[test]
    fn release_mic_before_delivery_and_keep_destination_order() {
        let mut capture = Session::default();
        let mut queue = Fifo::default();
        for n in 1..=4 {
            let press = Press {
                scene: format!("scene-{n}"),
                down: Instant::now(),
            };
            assert!(!queue.full());
            assert!(matches!(capture.toggle(press.clone()), Some(Job::Start(_))));
            capture.started();
            capture.toggle(press);
            capture.stopped();
            assert!(capture.claim(n));
            assert!(capture.finish(n));
            let started = queue.push(n, (n, format!("target-{n}")));
            assert_eq!(started.is_some(), n == 1);
        }
        assert!(queue.full());
        assert_eq!(queue.finish(9), None);
        for n in 2..=4 {
            assert_eq!(queue.finish(n - 1), Some((n, (n, format!("target-{n}")))));
            assert!(!queue.full());
            assert_eq!(queue.finish(n - 1), None);
        }
        assert!(queue.finish(4).is_none());
        assert!(queue.push(5, (5, "next".into())).is_some());
    }
}
