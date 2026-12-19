//! Bounded, process-local observations. Only static stage names and durations.
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, OnceLock},
};

const WINDOW: usize = 100;
#[derive(Default)]
struct Samples(VecDeque<u64>);

impl Samples {
    fn add(&mut self, ms: u64) -> (usize, u64, u64) {
        if self.0.len() == WINDOW {
            self.0.pop_front();
        }
        self.0.push_back(ms);
        let mut ordered: Vec<_> = self.0.iter().copied().collect();
        ordered.sort_unstable();
        let n = ordered.len();
        let rank = |p: usize| ordered[(p * n).div_ceil(100) - 1];
        (n, rank(50), rank(95))
    }
}

pub(super) fn observe(id: u64, stage: &'static str, ms: u64) {
    static DATA: OnceLock<Mutex<HashMap<&'static str, Samples>>> = OnceLock::new();
    let (n, p50, p95) = DATA
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(stage)
        .or_default()
        .add(ms);
    log::info!(target:"voconly::mic_metrics",
        "[Workflow] session={id} {stage}={ms} n={n} p50_ms={p50} p95_ms={p95}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_nearest_rank() {
        let mut s = Samples::default();
        assert_eq!(s.add(999), (1, 999, 999));
        for n in (2..=100).rev() {
            s.add(n);
        }
        assert_eq!(s.add(1), (100, 50, 95));
        assert_eq!(s.add(0), (100, 49, 94));
    }
}
