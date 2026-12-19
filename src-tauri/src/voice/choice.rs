//! The queue has one active editor. Only it can insert text, even when a
//! click races with the last token. All methods run under the controller lock.
use tokio::sync::oneshot;

#[derive(Default)]
pub(super) struct Choice {
    active: Option<(u64, Option<oneshot::Sender<()>>)>,
}

impl Choice {
    pub fn arm(&mut self, id: u64) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        self.active = Some((id, Some(tx)));
        rx
    }
    pub fn request(&mut self, id: u64) -> bool {
        let Some((current, tx)) = &mut self.active else {
            return false;
        };
        if *current != id {
            return false;
        }
        let Some(sender) = tx.take() else {
            return false;
        };
        sender.send(()).is_ok()
    }
    // A click acknowledged before the worker takes the lock always wins,
    // including the case where select! already returned the model output.
    pub fn close(&mut self, id: u64) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
        {
            matches!(self.active.take(), Some((_, None)))
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_can_win_only_once_and_only_for_its_editor() {
        let mut c = Choice::default();
        let mut wait = c.arm(5);
        assert!(!c.request(4));
        assert!(c.request(5));
        assert!(!c.request(5));
        assert!(wait.try_recv().is_ok());
        assert!(c.close(5));
        assert!(!c.close(5));
        let _wait = c.arm(6);
        assert!(!c.request(5));
        assert!(!c.close(5));
        assert!(!c.close(6));
        assert!(!c.request(6));
    }
}
