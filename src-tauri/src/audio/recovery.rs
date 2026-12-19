//! Recover failed live segments in memory. Do not write recordings to disk,
//! serialize audio to the webview or mix a late result into another session.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
enum Part {
    Missing(Arc<[f32]>),
    Text(String),
}

#[derive(Default, Clone)]
pub(crate) struct Segments(BTreeMap<u32, Part>);

impl Segments {
    pub fn queued(&mut self, index: u32, samples: Arc<[f32]>) {
        self.0.insert(index, Part::Missing(samples));
    }

    pub fn resolved(&mut self, index: u32, text: &str) {
        if let Some(part) = self.0.get_mut(&index) {
            // An empty successful transcription can be silence. Only a
            // transport/recognition error or an unfinished task is a gap.
            *part = Part::Text(text.to_owned());
        }
    }

    pub fn is_pending(&self, index: u32) -> bool {
        matches!(self.0.get(&index), Some(Part::Missing(_)))
    }

    fn has_gaps(&self) -> bool {
        self.0.values().any(|part| matches!(part, Part::Missing(_)))
    }

    // Only the missing intervals are sent again, in speaking order.
    pub fn retry(
        &mut self,
        mut transcribe: impl FnMut(&[f32], Option<&str>) -> Result<String, String>,
    ) {
        let mut context = String::new();
        for part in self.0.values_mut() {
            if let Part::Missing(audio) = part {
                let previous = (!context.is_empty()).then_some(context.as_str());
                let Ok(text) = transcribe(audio, previous) else {
                    context.clear();
                    continue;
                };
                if text.trim().is_empty() {
                    context.clear();
                    continue;
                }
                *part = Part::Text(text);
            }
            if let Part::Text(text) = part {
                if !context.is_empty() {
                    context.push(' ');
                }
                context.push_str(text);
                if let Some((at, _)) = context.char_indices().rev().nth(299) {
                    context.drain(..at);
                }
            }
        }
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecoveryView {
    id: u64,
    // A null entry is displayed as an explicit gap. No audio leaves Rust.
    parts: Vec<Option<String>>,
    missing_ms: u64,
}

#[derive(Default)]
pub(crate) struct Inbox {
    next_id: u64,
    latest: Option<u64>,
    entries: BTreeMap<u64, (Segments, bool)>,
}

impl Inbox {
    pub fn finish(&mut self, segments: Segments) {
        self.latest = None;
        if segments.has_gaps() {
            self.next_id += 1;
            self.entries.insert(self.next_id, (segments, false));
            self.latest = Some(self.next_id);
        }
    }

    pub fn latest(&self) -> Option<RecoveryView> {
        self.latest.and_then(|id| self.view(id))
    }

    fn view(&self, id: u64) -> Option<RecoveryView> {
        let (segments, _) = self.entries.get(&id)?;
        let mut missing_ms = 0;
        let parts = segments
            .0
            .values()
            .map(|part| match part {
                Part::Text(text) => Some(text.clone()),
                Part::Missing(samples) => {
                    missing_ms += samples.len() as u64 / 16;
                    None
                }
            })
            .collect();
        Some(RecoveryView {
            id,
            parts,
            missing_ms,
        })
    }

    pub fn start_retry(&mut self, id: u64) -> Result<Segments, String> {
        let (segments, busy) = self
            .entries
            .get_mut(&id)
            .ok_or("Recording no longer available")?;
        if *busy {
            return Err("Retry already in progress".into());
        }
        *busy = true;
        Ok(segments.clone())
    }

    pub fn complete_retry(&mut self, id: u64, updated: Option<Segments>) -> Option<RecoveryView> {
        let (segments, busy) = self.entries.get_mut(&id)?;
        *busy = false;
        if let Some(parts) = updated {
            *segments = parts;
        }
        self.view(id)
    }

    pub fn dismiss(&mut self, id: u64) {
        self.entries.remove(&id);
        if self.latest == Some(id) {
            self.latest = None;
        }
    }
}

// One retry only for explicit transient HTTP responses. Never blindly replay
// an uncertain upload, a client/auth error or a quota failure.
pub(crate) fn retry_delay(status: u16, retry_after: Option<&str>) -> Option<Duration> {
    if !matches!(status, 502..=504) {
        return None;
    }
    let ms = match retry_after {
        None => 500,
        Some(value) => match value.trim().parse::<u64>().ok()? {
            0 => 500,
            seconds @ 1..=2 => seconds * 1000,
            _ => return None,
        },
    };
    Some(Duration::from_millis(ms))
}

// Only cloud segments have retained samples and can safely time out early.
// Allow one brief retry for a short dictation, more time for each queued part.
pub(crate) fn stop_budget(cloud: bool, seconds: u64, outstanding: usize) -> std::time::Duration {
    let extra = (outstanding.saturating_sub(1) as u64).saturating_mul(15);
    let secs = if cloud {
        15_u64.saturating_add(seconds / 2).saturating_add(extra).min(300)
    } else { 300 };
    std::time::Duration::from_secs(secs)
}

#[cfg(test)]
mod tests {
    #[test]
    fn cloud_stop_deadline_tracks_backlog_and_length() {
        let budget = |seconds, tasks| super::stop_budget(true, seconds, tasks).as_secs();
        assert_eq!(budget(1,1),15);
        assert!(budget(8,3) > budget(8,1));
        assert!(budget(90,1) > budget(8,1));
        assert_eq!(budget(900,200),300);
        assert_eq!(super::stop_budget(false,1,1).as_secs(),300);
    }
    use super::*;
    #[test]
    fn only_retry_brief_transient_responses() {
        for code in [401, 403, 408, 429, 500, 501] {
            assert!(retry_delay(code, None).is_none());
        }
        assert_eq!(retry_delay(503, None), Some(Duration::from_millis(500)));
        assert_eq!(retry_delay(502, Some("2")), Some(Duration::from_secs(2)));
        assert!(retry_delay(504, Some("60")).is_none());
        assert!(retry_delay(503, Some("date")).is_none());
    }
    #[test]
    fn preserve_order_recover_only_gaps_and_release_audio() {
        let mut segments = Segments::default();
        let samples: Arc<[f32]> = vec![0.1; 95804].into();
        for i in [1, 0, 2] {
            segments.queued(i, samples.clone());
        }
        segments.resolved(0, "before");
        segments.resolved(2, "after");
        assert!(segments.is_pending(1));
        assert!(!segments.is_pending(0));
        assert!(!segments.is_pending(3));
        assert_eq!(Arc::strong_count(&samples), 2);
        let mut inbox = Inbox::default();
        inbox.finish(segments);
        let view = inbox.latest().unwrap();
        assert_eq!(view.missing_ms, 5987);
        assert_eq!(
            view.parts,
            vec![Some("before".to_string()), None, Some("after".to_string())]
        );
        let mut retry = inbox.start_retry(view.id).unwrap();
        assert!(inbox.start_retry(view.id).is_err());
        let mut calls = 0;
        retry.retry(|audio, previous| {
            assert_eq!(previous, Some("before"));
            assert_eq!(audio.len(), 95804);
            calls += 1;
            Ok("missing".into())
        });
        let result = inbox.complete_retry(view.id, Some(retry)).unwrap();
        assert_eq!(calls, 1);
        assert_eq!(result.missing_ms, 0);
        assert_eq!(result.parts[1].as_deref(), Some("missing"));
        assert_eq!(Arc::strong_count(&samples), 1);
    }
    #[test]
    fn pending_audio_survives_timeout_and_retry_failure_but_not_discard() {
        let mut segments = Segments::default();
        segments.queued(0, vec![1.0; 16000].into());
        let mut inbox = Inbox::default();
        inbox.finish(segments);
        let id = inbox.latest().unwrap().id;
        let mut retry = inbox.start_retry(id).unwrap();
        retry.retry(|_, _| Err("503".into()));
        let view = inbox.complete_retry(id, Some(retry)).unwrap();
        assert_eq!(view.parts, vec![None]);
        inbox.finish(Segments::default());
        assert!(inbox.latest().is_none());
        let old = inbox.start_retry(id).unwrap();
        inbox.dismiss(id);
        assert!(inbox.complete_retry(id, Some(old)).is_none());
        assert!(inbox.start_retry(id).is_err());
    }
    #[test]
    fn silence_and_complete_recordings_do_not_trigger_recovery() {
        let mut segments = Segments::default();
        segments.queued(0, vec![0.0; 16000].into());
        segments.resolved(0, "");
        let mut inbox = Inbox::default();
        inbox.finish(segments);
        assert!(inbox.latest().is_none());
    }
}
