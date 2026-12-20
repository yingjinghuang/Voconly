//! One immutable ASR snapshot, at most one model call and one insertion.
//! The WebView displays progress and consumes a receipt. It never authorizes
//! a second paste, even if it reloads while the provider is running.
use super::{elapsed, metrics, smart::Guard, Controller, Notice};
use crate::{
    audio::recovery::RecoveryView,
    commands::{dictionary, llm, performance::LlmPerformanceState},
    history::{self, HistoryRecord},
    llm::{LlmResponse, UserPromptPresets},
    text_input::{InputOutcome, InputStatus},
    AppServices,
};
use std::time::Instant;
use tauri::{AppHandle, Manager};

#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Receipt {
    Empty,
    Recovery {
        item: RecoveryView,
        duration: u32,
    },
    Delivered {
        delivery: InputOutcome,
        record: Option<HistoryRecord>,
        // Keep a copy available to the UI even if SQLite failed.
        unsaved: Option<String>,
        warning: Option<String>,
        learned: bool,
        guarded: bool,
    },
}

pub(super) struct Work {
    pub scene: String,
    pub stopped: Instant,
    pub duration: u32,
    snapshot: crate::DictationSnapshot,
    queued_at: Instant,
    edit: Result<Option<Edit>, String>,
    #[cfg(any(windows, target_os = "macos"))]
    target: Option<crate::text_input::InputTarget>,
}

// Match countWords in src/utils/i18n.ts, including UTF-16 length in CJK
// mode. Keep historical dashboard totals comparable after the migration.
fn word_count(text: &str) -> u32 {
    let mut chinese = 0;
    let mut letters = 0;
    let mut units = 0;
    let mut words = 0;
    let mut space = true;
    for c in text.chars() {
        let blank = (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}';
        if !blank {
            chinese += u32::from(('一'..='龥').contains(&c));
            letters += u32::from(c.is_ascii_alphabetic());
            units += c.len_utf16() as u32;
            words += u32::from(space);
        }
        space = blank;
    }
    if chinese >= letters {
        units
    } else {
        words
    }
}

fn prompt(
    enabled: bool,
    kind: &str,
    custom: Option<&str>,
    saved: Option<&UserPromptPresets>,
    defaults: &UserPromptPresets,
) -> Option<String> {
    if !enabled {
        return None;
    }
    if let Some(value) = custom.filter(|p| !p.trim().is_empty()) {
        return Some(value.into());
    }
    if matches!(kind, "noPolish" | "") {
        return None;
    }
    for (presets, name) in [
        (saved, kind),
        (Some(defaults), kind),
        (saved, "lightPolish"),
        (Some(defaults), "lightPolish"),
    ] {
        let text = llm::get_preset_prompt(presets, name);
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    None
}

struct Edit {
    prompt: String,
    route: llm::VoiceRoute,
    builtin_light: bool,
    guard: Option<Guard>,
}

fn scene_prompt(
    app: &AppHandle,
    scene_id: &str,
    raw: &str,
    defaults: &UserPromptPresets,
) -> Result<Option<Edit>, String> {
    let services = app.state::<AppServices>();
    let config = services.config.lock().map_err(|e| e.to_string())?;
    let Some(scene) = config.scenes.iter().find(|s| s.id == scene_id) else {
        return Err("The selected recording scene no longer exists".into());
    };
    let llm = &config.global_model_config.llm;
    let enabled =
        llm.enabled != Some(false) && !llm.provider_id.is_empty() && !llm.model.is_empty();
    Ok(prompt(
        enabled,
        &scene.prompt_type,
        scene.custom_prompt.as_deref(),
        config.llm_prompt_presets.as_ref(),
        defaults,
    )
    .map(|prompt| {
        let builtin_light = crate::llm::light_polish::is_builtin(
            &scene.prompt_type,
            scene.custom_prompt.as_deref(),
            &prompt,
        );
        // Snapshot the policy along with the provider. Never short-circuit
        // Traditional Chinese conversion or user-edited instructions.
        let guard = (builtin_light
            && config.smart_polish
            && config.output_script == "zh-CN"
            && raw.contains(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
        .then(|| {
            let mut guard = Guard::default();
            if config.user_dictionary.enabled {
                for entry in &config.user_dictionary.entries {
                    guard.remember(raw, &entry.word, &entry.aliases);
                }
            }
            guard
        });
        Edit {
            prompt,
            route: llm::VoiceRoute::from_config(&config),
            builtin_light,
            guard,
        }
    }))
}

enum Output {
    Raw,
    Edited(String),
    Fallback(String),
}

fn resolve(result: Result<LlmResponse, String>) -> Output {
    match result {
        Ok(r) if r.success && !r.text.trim().is_empty() => Output::Edited(r.text),
        Ok(r) => Output::Fallback(
            r.error
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "empty_response".into()),
        ),
        Err(error) => Output::Fallback(error),
    }
}

// Keep the settings diagnostic on the newest recording. An older delivery
// still contributes a latency sample, even after another shortcut was pressed.
fn observe(app: &AppHandle, id: u64, label: &'static str, ms: u64) {
    metrics::observe(id, label, ms);
    let state = app.state::<crate::AppState>();
    if let Ok(mut diagnostic) = state.last_recording_diagnostic.lock() {
        if super::latest_session(app, id) {
            diagnostic.timings.insert(label.into(), ms);
        }
    };
}

// Freeze everything that would be replaced by the next microphone start.
// This runs on the capture worker before releasing the recorder.
pub(super) fn freeze(
    app: &AppHandle,
    id: u64,
    scene: String,
    stopped: Instant,
    duration: u32,
    defaults: &UserPromptPresets,
) -> Result<Work, String> {
    let snapshot = crate::get_dictation_snapshot(app.clone())?;
    observe(
        app,
        id,
        if snapshot.recovery.is_some() {
            "stop_to_recovery_ms"
        } else {
            "stop_to_asr_result_ms"
        },
        elapsed(stopped),
    );
    #[cfg(any(windows, target_os = "macos"))]
    let target = app
        .state::<crate::AppState>()
        .recording_input_target
        .lock()
        .map_err(|e| e.to_string())?
        .take();
    let edit = scene_prompt(app, &scene, &snapshot.text, defaults);
    if let Err(e) = crate::clear_capture_preview(app.clone()) {
        log::warn!("[Voice] Preview cleanup: {e}");
    }
    Ok(Work {
        scene,
        stopped,
        duration,
        snapshot,
        edit,
        queued_at: Instant::now(),
        #[cfg(any(windows, target_os = "macos"))]
        target,
    })
}

async fn edit_live(app: &AppHandle, id: u64, scene: &str, raw: &str, edit: Edit) -> (Output, bool) {
    if edit.guard.as_ref().is_some_and(|guard| guard.skip(raw)) {
        log::info!(target:"voconly::edit_metrics", "[SmartPolish] session={id} decision=local");
        return (Output::Raw, false);
    }
    let service = match edit.route.provider.as_str() {
        "codex" => "codex_polish_ms",
        "uai" => "uai_polish_ms",
        _ => "other_polish_ms",
    };
    let mut notice = Notice::new(id, scene.to_owned(), "polishing");
    notice.text_len = raw.encode_utf16().count();
    let voice = app.state::<Controller>();
    let choice = voice.0.lock().ok().and_then(|mut c| {
        if c.session.id != id {
            return None;
        }
        notice.can_use_original = edit.builtin_light;
        let choice = edit.builtin_light.then(|| c.choice.arm(id));
        c.latest = Some(notice.clone());
        choice
    });
    notice.send(app);
    let start = Instant::now();
    let request = llm::process_scene(
        app.clone(),
        app.state::<AppServices>(),
        app.state::<LlmPerformanceState>(),
        scene.to_owned(),
        raw.to_owned(),
        Some(edit.prompt),
        Some((id, edit.route)),
    );
    let response = if let Some(mut skip) = choice {
        // Drop the losing future. No background task owns an insertion.
        let result = tokio::select! {
            biased;
            _ = &mut skip => None,
            result = request => Some(result),
        };
        let clicked = voice.0.lock().is_ok_and(|mut c| {
            if let Some(n) = c.latest.as_mut().filter(|n| n.id == id) {
                n.can_use_original = false;
            }
            c.choice.close(id)
        });
        if clicked {
            None
        } else {
            result
        }
    } else {
        Some(request.await)
    };
    let ms = elapsed(start);
    let Some(response) = response else {
        observe(app, id, "polish_until_skip_ms", ms);
        log::info!(target:"voconly::edit_metrics","[SmartPolish] session={id} decision=manual");
        return (Output::Raw, false);
    };
    let resolved = resolve(response);
    if let Output::Edited(edited) = &resolved {
        observe(app, id, service, ms);
        observe(app, id, "asr_to_llm_result_ms", ms);
        if let Some(guard) = edit.guard {
            if let Some(reason) = guard.check(raw, edited) {
                log::info!(target:"voconly::edit_metrics","[SmartPolish] session={id} decision=protected reason={reason}");
                return (Output::Raw, true);
            }
            log::info!(target:"voconly::edit_metrics","[SmartPolish] session={id} decision=edited");
        }
    } else {
        observe(app, id, "asr_to_llm_failure_ms", ms);
    }
    (resolved, false)
}

pub(super) async fn execute(app: AppHandle, id: u64, work: Work) -> Result<Receipt, String> {
    observe(&app, id, "queue_wait_ms", elapsed(work.queued_at));
    if let Some(item) = work.snapshot.recovery {
        return Ok(Receipt::Recovery {
            item,
            duration: work.duration,
        });
    }
    let raw = work.snapshot.text;
    if raw.trim().is_empty() {
        return Ok(Receipt::Empty);
    }

    let (output, guarded) = match work.edit {
        Err(error) => (Output::Fallback(error), false),
        Ok(None) => (Output::Raw, false),
        Ok(Some(edit)) => edit_live(&app, id, &work.scene, &raw, edit).await,
    };
    let (text, original, warning, metric) = match output {
        Output::Raw => (raw, None, None, "stop_to_raw_delivery_ms"),
        Output::Edited(edited) => (edited, Some(raw), None, "stop_to_polished_delivery_ms"),
        Output::Fallback(error) => (raw, None, Some(error), "stop_to_fallback_delivery_ms"),
    };
    if warning.is_none() {
        Notice::new(id, work.scene, "inserting").send(&app);
    }
    let started = Instant::now();
    // A clipboard error or late acknowledgement may follow a successful
    // paste. Never retry with the other text in that case.
    #[cfg(any(windows, target_os = "macos"))]
    let input = crate::insert_for_target(app.clone(), text.clone(), work.target, true, Some(id));
    #[cfg(not(any(windows, target_os = "macos")))]
    let input = crate::simulate_input(app.clone(), text.clone());
    let delivery = input.await.unwrap_or_else(|error| {
        InputOutcome::new(InputStatus::Uncertain, "keyboard", Some(error), false)
    });
    observe(&app, id, "final_text_to_insertion_ms", elapsed(started));
    observe(
        &app,
        id,
        if matches!(
            delivery.status,
            InputStatus::Submitted | InputStatus::Confirmed
        ) {
            metric
        } else {
            "stop_to_manual_recovery_ms"
        },
        elapsed(work.stopped),
    );

    let store = app.clone();
    let content = text.clone();
    let duration = work.duration;
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let count = word_count(&content);
        let timestamp = chrono::Utc::now().timestamp_millis() as u64;
        let record = history::add_history_record(
            content.clone(),
            duration,
            count,
            timestamp,
            original.clone(),
        );
        let learned = original.filter(|raw| *raw != content).is_some_and(|raw| {
            dictionary::learn_dictionary_correction(store.state::<AppServices>(), raw, content)
                .is_ok_and(|r| r.status != "ignored")
        });
        record.map(|r| (r, learned))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    let (record, unsaved, learned) = match saved {
        Ok((record, learned)) => (Some(record), None, learned),
        Err(e) => {
            log::warn!("[Voice] Session {id} history failed: {e}");
            (None, Some(text), false)
        }
    };
    Ok(Receipt::Delivered {
        delivery,
        record,
        unsaved,
        warning,
        learned,
        guarded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_history_counts() {
        for (text, n) in [
            ("", 0),
            ("API  12\nVienna", 3),
            ("周二 12 人。", 6),
            ("你好 🌍", 4),
            ("hello\u{feff}world", 2),
        ] {
            assert_eq!(word_count(text), n);
        }
    }
    #[test]
    fn scene_defaults_keep_language_and_user_overrides() {
        let mut defaults = UserPromptPresets::default();
        defaults.light_polish = "localized light".into();
        defaults.translate = "localized translate".into();
        let mut saved = UserPromptPresets::default();
        saved.light_polish = "edited".into();
        saved
            .custom_presets
            .insert("lab".into(), "exact custom".into());
        let choose = |kind| prompt(true, kind, None, Some(&saved), &defaults);
        assert!(choose("noPolish").is_none());
        assert!(choose("").is_none());
        assert!(prompt(false, "translate", Some("override"), None, &defaults).is_none());
        assert_eq!(choose("lightPolish").unwrap(), "edited");
        assert_eq!(choose("translate").unwrap(), "localized translate");
        assert_eq!(choose("lab").unwrap(), "exact custom");
        assert_eq!(choose("deleted").unwrap(), "edited");
        assert_eq!(
            prompt(true, "translate", Some("override"), None, &defaults).unwrap(),
            "override"
        );
    }
    #[test]
    fn never_paste_empty_or_failed_edits() {
        let response = |success, text: &str| {
            Ok(LlmResponse {
                success,
                text: text.into(),
                error: None,
                tokens_used: None,
            })
        };
        assert!(matches!(
            resolve(response(true, "hello")),
            Output::Edited(_)
        ));
        assert!(matches!(resolve(response(true, "  ")), Output::Fallback(_)));
        assert!(matches!(
            resolve(response(false, "invalid")),
            Output::Fallback(_)
        ));
        assert!(matches!(
            resolve(Err("timeout".into())),
            Output::Fallback(_)
        ));
    }
}
