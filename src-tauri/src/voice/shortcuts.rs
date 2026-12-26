//! Pure shortcut matching. Only configured tokens are retained, never typed text.
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const CHORD: Duration = Duration::from_millis(100);
const BOUNCE: Duration = Duration::from_millis(150);

#[derive(Clone, Debug)]
pub(super) struct Press {
    pub scene: String,
    pub down: Instant,
}

#[derive(Default)]
pub(super) struct Decision {
    pub block: bool,
    pub press: Option<Press>,
    pub wake: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Matcher {
    bindings: Vec<(String, Vec<String>)>,
    relevant: HashSet<String>,
    held: HashSet<String>,
    pending: Option<(String, Press)>,
    recent: HashMap<String, Instant>,
    hook_epoch: u64,
}

fn normalize(key: &str) -> String {
    let key = key.trim();
    if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() {
        return format!("Digit{key}");
    }
    if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() {
        return format!("Key{}", key.to_ascii_uppercase());
    }
    let lower = key.to_ascii_lowercase();
    if lower.starts_with('f') && lower[1..].parse::<u8>().is_ok() {
        return key.to_ascii_uppercase();
    }
    match lower.as_str() {
        "leftctrl" => "LeftCtrl",
        "rightctrl" => "RightCtrl",
        "leftshift" => "LeftShift",
        "rightshift" => "RightShift",
        #[cfg(target_os = "macos")]
        "leftalt" => "LeftOption",
        #[cfg(target_os = "macos")]
        "rightalt" => "RightOption",
        #[cfg(not(target_os = "macos"))]
        "leftalt" => "LeftAlt",
        #[cfg(not(target_os = "macos"))]
        "rightalt" => "RightAlt",
        "leftwin" | "leftwindows" => "LeftWindows",
        "rightwin" | "rightwindows" => "RightWindows",
        "." => "Period",
        "/" => "Slash",
        "," => "Comma",
        ";" => "Semicolon",
        "=" => "Equal",
        "-" => "Minus",
        "`" => "Backquote",
        "[" => "BracketLeft",
        "]" => "BracketRight",
        "\\" => "Backslash",
        "'" => "Quote",
        _ => key,
    }
    .into()
}

impl Matcher {
    /// Do not keep a key held, or fire a pending chord, across listener loss.
    pub fn sync_hook_epoch(&mut self, epoch: u64) {
        if self.hook_epoch != epoch {
            self.held.clear();
            self.pending = None;
            self.recent.clear();
            self.hook_epoch = epoch;
        }
    }

    pub fn new(bindings: Vec<(String, String)>) -> Self {
        let mut next = Self::default();
        for (scene, shortcut) in bindings {
            let keys: Vec<_> = shortcut.split('+').map(normalize).collect();
            if scene.is_empty()
                || keys
                    .iter()
                    .any(|k| k.is_empty() || k == "Escape" || k == "Unknown")
            {
                continue;
            }
            next.relevant.extend(keys.iter().cloned());
            next.bindings.push((scene, keys));
        }
        next
    }

    fn admit(&mut self, press: Press, now: Instant) -> Option<Press> {
        if self
            .recent
            .get(&press.scene)
            .is_some_and(|last| now.saturating_duration_since(*last) < BOUNCE)
        {
            return None;
        }
        self.recent.insert(press.scene.clone(), now);
        Some(press)
    }

    pub fn expire(&mut self, now: Instant) -> Option<Press> {
        let (_, press) = self.pending.as_ref()?;
        if now < press.down + CHORD {
            return None;
        }
        let (_, press) = self.pending.take()?;
        self.admit(press, now)
    }

    pub fn key(&mut self, key: &str, down: bool, now: Instant) -> Decision {
        #[cfg(target_os = "macos")]
        let key = match key {
            "RightAlt" => "RightOption",
            "LeftAlt" => "LeftOption",
            _ => key,
        };
        let mut result = Decision::default();
        if !down {
            self.held.remove(key);
            if self.pending.as_ref().is_some_and(|(k, _)| k == key) {
                if let Some((_, press)) = self.pending.take() {
                    result.press = self.admit(press, now);
                }
            }
            return result;
        }
        if self.held.contains(key) {
            return result;
        }
        self.pending = None;
        if !self.relevant.contains(key) {
            return result;
        }
        self.held.insert(key.into());
        let Some((scene, keys)) = self.bindings.iter().find(|(_, keys)| {
            keys.len() == self.held.len() && keys.iter().all(|k| self.held.contains(k))
        }) else {
            return result;
        };
        result.block = true;
        let press = Press {
            scene: scene.clone(),
            down: now,
        };
        if keys.len() == 1
            && self
                .bindings
                .iter()
                .any(|(_, b)| b.len() > 1 && b[0] == key)
        {
            self.pending = Some((key.into(), press));
            result.wake = Some(now + CHORD);
        } else {
            result.press = self.admit(press, now);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listener_recovery_discards_lost_releases_and_pending_chords() {
        let now = Instant::now();
        let mut m = Matcher::new(vec![("a".into(), "RightOption".into())]);
        m.sync_hook_epoch(1);
        assert!(m.key("RightOption", true, now).press.is_some());
        // The release was lost while the tap was disabled.
        m.sync_hook_epoch(2);
        assert!(m.key("RightOption", true, now + BOUNCE).press.is_some());

        let mut m = Matcher::new(vec![
            ("a".into(), "RightOption".into()),
            ("b".into(), "RightOption+Period".into()),
        ]);
        m.sync_hook_epoch(1);
        assert!(m.key("RightOption", true, now).wake.is_some());
        m.sync_hook_epoch(2);
        assert!(m.expire(now + CHORD).is_none());
        assert!(m.key("Period", true, now + CHORD).press.is_none());
    }

    #[test]
    fn unchanged_listener_preserves_held_keys_and_repeat_protection() {
        let now = Instant::now();
        let mut m = Matcher::new(vec![("a".into(), "RightOption".into())]);
        m.sync_hook_epoch(1);
        assert!(m.key("RightOption", true, now).press.is_some());
        m.sync_hook_epoch(1);
        assert!(m.key("RightOption", true, now + BOUNCE).press.is_none());
    }
    #[derive(serde::Deserialize)]
    struct Trace {
        name: String,
        bindings: Vec<String>,
        events: Vec<(u64, String)>,
        hits: Vec<(String, u64, u64)>,
    }
    #[test]
    fn replay_legacy_shortcuts() {
        let traces: Vec<Trace> =
            serde_json::from_str(include_str!("../../../tests/shortcuts-0.6.11.json")).unwrap();
        assert_eq!(traces.len(), 14);
        for trace in traces {
            let mut matcher = Matcher::new(
                trace
                    .bindings
                    .into_iter()
                    .enumerate()
                    .map(|(i, k)| (i.to_string(), k))
                    .collect(),
            );
            let start = Instant::now();
            let mut hits = vec![];
            let mut save = |hit: Press, at: Instant| {
                hits.push((
                    hit.scene,
                    (hit.down - start).as_millis() as u64,
                    (at - start).as_millis() as u64,
                ))
            };
            let mut wake = None;
            for (ms, token) in trace.events {
                let now = start + Duration::from_millis(ms);
                if let Some(due) = wake.filter(|due| *due <= now) {
                    if let Some(hit) = matcher.expire(due) {
                        save(hit, due);
                    }
                    wake = None;
                }
                let r = matcher.key(token.trim_start_matches('-'), !token.starts_with('-'), now);
                if let Some(hit) = r.press {
                    save(hit, now);
                }
                wake = r.wake.or(wake);
            }
            if let Some(due) = wake {
                if let Some(hit) = matcher.expire(due) {
                    save(hit, due);
                }
            }
            assert_eq!(hits, trace.hits, "{}", trace.name);
        }
    }
    #[test]
    fn mac_scene_keys_are_distinct_and_auto_repeat_is_ignored() {
        let mut m = Matcher::new(vec![
            ("light".into(), "RightOption".into()),
            ("professional".into(), "LeftShift+RightOption".into()),
        ]);
        let now = Instant::now();
        assert!(m.key("LeftOption", true, now).press.is_none());
        m.key("LeftOption", false, now);
        assert_eq!(
            m.key("RightOption", true, now).press.unwrap().scene,
            "light"
        );
        assert!(m.key("RightOption", true, now).press.is_none());
        m.key("RightOption", false, now);
        assert!(m.key("LeftShift", true, now).press.is_none());
        assert_eq!(
            m.key("RightOption", true, now).press.unwrap().scene,
            "professional"
        );
    }

    #[test]
    fn rebinding_drops_pending_taps_and_does_not_eat_unrelated_keys() {
        let mut m = Matcher::new(vec![
            ("a".into(), "RightAlt".into()),
            ("b".into(), "RightAlt+.".into()),
        ]);
        let now = Instant::now();
        assert!(m.key("RightAlt", true, now).wake.is_some());
        m = Matcher::new(vec![]);
        assert!(m.expire(now + CHORD).is_none());
        assert!(!m.key("Period", true, now).block);
        assert!(m.held.is_empty());
    }
}
