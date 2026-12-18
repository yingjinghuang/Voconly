//! One immutable ASR snapshot, at most one model call and one insertion.
//! The WebView displays progress and consumes a receipt. It never authorizes
//! a second paste, even if it reloads while the provider is running.
use super::{elapsed, Notice};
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
    },
}

pub(super) struct Work {
    pub scene: String,
    pub stopped: Instant,
    pub duration: u32,
    pub defaults: UserPromptPresets,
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

fn scene_prompt(app: &AppHandle, work: &Work) -> Result<Option<String>, String> {
    let services = app.state::<AppServices>();
    let config = services.config.lock().map_err(|e| e.to_string())?;
    let Some(scene) = config.scenes.iter().find(|s| s.id == work.scene) else {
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
        &work.defaults,
    ))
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

fn timing(app: &AppHandle, label: &str, since: Instant) {
    let _ = crate::record_workflow_timing(app.clone(), label.into(), elapsed(since));
}

pub(super) async fn execute(app: AppHandle, id: u64, work: Work) -> Result<Receipt, String> {
    let snapshot = crate::get_dictation_snapshot(app.clone())?;
    if let Some(item) = snapshot.recovery {
        timing(&app, "stop_to_recovery_ms", work.stopped);
        return Ok(Receipt::Recovery {
            item,
            duration: work.duration,
        });
    }
    let raw = snapshot.text;
    timing(&app, "stop_to_asr_result_ms", work.stopped);
    if raw.trim().is_empty() {
        return Ok(Receipt::Empty);
    }

    let output = match scene_prompt(&app, &work) {
        Err(error) => Output::Fallback(error),
        Ok(None) => Output::Raw,
        Ok(Some(prompt)) => {
            let mut notice = Notice::new(id, work.scene.clone(), "polishing");
            notice.text_len = raw.encode_utf16().count();
            notice.send(&app);
            let start = Instant::now();
            let response = llm::llm_process_text_for_scene_with_progress(
                app.clone(),
                app.state::<AppServices>(),
                app.state::<LlmPerformanceState>(),
                work.scene.clone(),
                raw.clone(),
                Some(prompt),
            )
            .await;
            let resolved = resolve(response);
            timing(
                &app,
                if matches!(resolved, Output::Edited(_)) {
                    "asr_to_llm_result_ms"
                } else {
                    "asr_to_llm_failure_ms"
                },
                start,
            );
            resolved
        }
    };
    let (text, original, warning, metric) = match output {
        Output::Raw => (raw, None, None, "stop_to_raw_delivery_ms"),
        Output::Edited(edited) => (edited, Some(raw), None, "stop_to_polished_delivery_ms"),
        Output::Fallback(error) => (raw, None, Some(error), "stop_to_fallback_delivery_ms"),
    };
    if warning.is_none() {
        Notice::new(id, work.scene, "inserting").send(&app);
    }
    let _ = crate::clear_preview_text(app.clone()).await;
    let started = Instant::now();
    // A clipboard error or late acknowledgement may follow a successful
    // paste. Never retry with the other text in that case.
    #[cfg(windows)]
    let input = crate::insert_windows_text(app.clone(), text.clone(), true);
    #[cfg(not(windows))]
    let input = crate::simulate_input(app.clone(), text.clone());
    let delivery = input.await.unwrap_or_else(|error| {
        InputOutcome::new(InputStatus::Uncertain, "keyboard", Some(error), false)
    });
    timing(&app, "final_text_to_insertion_ms", started);
    timing(&app, metric, work.stopped);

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
