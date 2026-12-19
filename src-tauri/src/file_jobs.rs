//! The native task owns the original from decode through persistence. The
//! WebView supplies a localized preset and receives only an id or progress.
use crate::{
    commands::{llm, performance::LlmPerformanceState, transcribe},
    AppServices,
};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use voconly::file_transcription::{
    get_file_transcription, persist_file_transcription, FileTranscriptionRecord as Record,
};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    path: String,
    name: String,
    size: u64,
    duration: f64,
    asr_model_id: String,
}

#[derive(serde::Deserialize)]
pub struct Edit {
    name: String,
    prompt: String,
}

static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

async fn persist(record: Record) -> Result<Record, String> {
    tauri::async_runtime::spawn_blocking(move || {
        persist_file_transcription(&record)?;
        Ok(record)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn apply(
    record: &mut Record,
    result: Result<crate::llm::LlmResponse, String>,
    model: String,
    name: String,
) {
    let error = match result {
        Ok(response) if response.success && !response.text.trim().is_empty() => {
            record.processed_text = Some(response.text);
            record.ai_model_id = Some(model);
            record.ai_prompt_name = Some(name);
            record.ai_status = Some("completed".into());
            record.ai_error = None;
            return;
        }
        Ok(response) => response
            .error
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "EMPTY_AI_RESPONSE".into()),
        Err(error) => error,
    };
    record.ai_status = Some("error".into());
    record.ai_error = Some(error);
}

#[derive(serde::Serialize)]
pub struct JobResult {
    id: String,
    error: Option<String>,
    edited: bool,
}

#[tauri::command]
pub async fn run_file_job(
    app: AppHandle,
    source: Option<Source>,
    id: Option<String>,
    edit: Option<Edit>,
) -> Result<JobResult, String> {
    BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "A file transcription is already running".to_string())?;
    let _permit = Permit;
    let services = app.state::<AppServices>();
    let original_route = {
        let config = services.config.lock().map_err(|e| e.to_string())?;
        llm::VoiceRoute::from_config(&config)
    };
    let mut record = match (source, id) {
        (None, Some(id)) if edit.is_some() => get_file_transcription(id).await?,
        (Some(file), None) => {
            let result = transcribe::transcribe_audio_streaming(
                app.state::<AppServices>(),
                transcribe::TranscribeRequest {
                    scene_id: "__file_transcription__".into(),
                    audio_path: file.path.clone(),
                    language: None,
                    translate: None,
                    initial_prompt: None,
                },
                app.clone(),
            )
            .await?;
            let duration = if file.duration > 0.0 {
                file.duration.ceil() as u32
            } else {
                result.segments.last().map_or(0, |s| s.end.ceil() as u32)
            };
            let now = chrono::Utc::now();
            let timestamp = now.timestamp_millis() as u64;
            // Keep the historical JS UTF-16 character count for file statistics.
            let record = Record {
                id: format!("ft-{}-{}", timestamp, now.timestamp_subsec_nanos()),
                filename: file.name,
                file_path: Some(file.path),
                file_size: file.size,
                duration,
                word_count: result.text.encode_utf16().count() as u32,
                transcript_text: result.text,
                timestamp,
                asr_model_id: file.asr_model_id,
                processed_text: None,
                ai_status: None,
                ai_error: None,
                ai_model_id: None,
                ai_prompt_name: None,
            };
            // Commit before any optional AI call, including if the view is closed.
            persist(record).await?
        }
        _ => return Err("Invalid file transcription request".into()),
    };

    if let Some(edit) = edit.filter(|_| !record.transcript_text.trim().is_empty()) {
        let _ = app.emit("file-processing", ());
        let config = services.config.lock().map_err(|e| e.to_string())?.clone();
        let response = if llm::VoiceRoute::from_config(&config) != original_route {
            Err("Polishing settings changed during transcription".into())
        } else {
            llm::process_file(
                &config,
                app.state::<LlmPerformanceState>(),
                record.transcript_text.clone(),
                edit.prompt,
            )
            .await
        };
        apply(
            &mut record,
            response,
            config.global_model_config.llm.model,
            edit.name,
        );
        record = persist(record).await?;
    }
    Ok(JobResult {
        id: record.id,
        error: record.ai_error,
        edited: record.processed_text.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reprocess_original_and_keep_last_success_on_error_or_empty() {
        let mut r: Record = serde_json::from_str(
            r#"{"id":"a","filename":"x","fileSize":1,"duration":2,
            "transcriptText":"原文","wordCount":2,"timestamp":1,"asrModelId":"asr"}"#,
        )
        .unwrap();
        let response = |s: &str| {
            Ok(crate::llm::LlmResponse {
                success: true,
                text: s.into(),
                error: None,
                tokens_used: None,
            })
        };
        apply(&mut r, response("整理"), "first".into(), "light".into());
        for result in [response("  "), Err("timeout".into())] {
            apply(&mut r, result, "second".into(), "retry".into());
            assert_eq!(r.transcript_text, "原文");
            assert_eq!(r.processed_text.as_deref(), Some("整理"));
            assert_eq!(r.ai_model_id.as_deref(), Some("first"));
            assert_eq!(r.ai_status.as_deref(), Some("error"));
        }
    }
}
