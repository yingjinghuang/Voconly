#[cfg(feature = "local-asr")]
use crate::backends::{
    BackendType, SpeechBackend, TranscribeParams, TranscribeResult as BackendTranscribeResult,
};
use crate::config::{AppConfig, AppServices};
use crate::dictionary::{DictionaryMatcher, UserDictionary};
#[cfg(feature = "local-asr")]
use crate::model_manager::ModelManager;
use ferrous_opencc::{config::BuiltinConfig, OpenCC};
use log::{debug, info, warn};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

// Windows 平台：导入 CommandExt trait 以使用 creation_flags 方法
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

/// Transcribe request parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeRequest {
    /// Scene ID to determine which model to use
    pub scene_id: String,
    /// Audio file path (WAV format recommended)
    pub audio_path: String,
    /// Optional language override (e.g., "zh", "en", "auto")
    pub language: Option<String>,
    /// Whether to translate to English
    pub translate: Option<bool>,
    /// Optional initial prompt
    pub initial_prompt: Option<String>,
}

/// Transcribe response
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeResponse {
    /// Recognized text
    pub text: String,
    /// Detected or specified language
    pub language: Option<String>,
    /// Transcription segments (if available)
    pub segments: Vec<TranscribeSegment>,
}

/// Transcribe segment
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeSegment {
    /// Segment text
    pub text: String,
    /// Start time in seconds
    pub start: f32,
    /// End time in seconds
    pub end: f32,
}

/// 内部转录结果（包含性能数据）
#[derive(Debug, Clone)]
pub struct TranscribeResultInternal {
    pub text: String,
    pub model_id: String,
    pub transcribe_time_ms: u64,
    pub audio_duration_ms: u64,
    pub device: String, // "GPU" 或 "CPU"
}

/// Lazy-initialized OpenCC converter for Traditional to Simplified Chinese
static OPENCC_CONVERTER: Lazy<Option<OpenCC>> =
    Lazy::new(|| match OpenCC::from_config(BuiltinConfig::Tw2sp) {
        Ok(converter) => {
            info!("[OpenCC] Converter initialized successfully");
            Some(converter)
        }
        Err(e) => {
            info!("[OpenCC] Failed to initialize converter: {}", e);
            None
        }
    });

/// Lazy-initialized OpenCC converter for Simplified to Traditional Chinese
static OPENCC_S2T_CONVERTER: Lazy<Option<OpenCC>> =
    Lazy::new(|| match OpenCC::from_config(BuiltinConfig::S2t) {
        Ok(converter) => {
            info!("[OpenCC] S2t converter initialized successfully");
            Some(converter)
        }
        Err(e) => {
            info!("[OpenCC] Failed to initialize S2t converter: {}", e);
            None
        }
    });

/// Convert traditional Chinese to simplified Chinese
pub fn to_simplified_chinese(text: &str) -> String {
    if let Some(converter) = OPENCC_CONVERTER.as_ref() {
        converter.convert(text)
    } else {
        text.to_string()
    }
}

/// Convert simplified Chinese to traditional Chinese
pub fn to_traditional_chinese(text: &str) -> String {
    if let Some(converter) = OPENCC_S2T_CONVERTER.as_ref() {
        converter.convert(text)
    } else {
        text.to_string()
    }
}

/// 检测文本是否包含中文字符
pub fn contains_chinese(text: &str) -> bool {
    text.chars().any(|c| {
        // CJK Unified Ideographs: U+4E00 - U+9FFF
        // CJK Unified Ideographs Extension A: U+3400 - U+4DBF
        // CJK Compatibility Ideographs: U+F900 - U+FAFF
        matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}')
    })
}

/// Convert backend result to response
#[cfg(feature = "local-asr")]
fn convert_result(
    result: BackendTranscribeResult,
    dictionary: &UserDictionary,
    backend_type: BackendType,
    output_script: &str,
) -> TranscribeResponse {
    // 检测文本是否包含中文字符，只有中文才需要繁简转换
    let detected_lang = result.language.as_deref().unwrap_or("unknown");
    let is_chinese = contains_chinese(&result.text);

    debug!(
        "[Transcribe] 检测语言字段: {}, 文本是否含中文: {}, 输出文字: {}",
        detected_lang, is_chinese, output_script
    );

    // 根据配置决定转换方向
    let convert_text = |text: &str| -> String {
        if !contains_chinese(text) {
            debug!("[Transcribe] 文本不含中文，跳过转换");
            return text.to_string();
        }

        info!("[Transcribe] 输出文字设置: {}, 执行转换", output_script);
        match output_script {
            "zh-TW" => {
                info!("[Transcribe] 执行简体转繁体转换，原文: {}", text.chars().take(50).collect::<String>());
                let converted = to_traditional_chinese(text);
                info!("[Transcribe] 转换结果: {}", converted.chars().take(50).collect::<String>());
                converted
            }
            _ => {
                info!("[Transcribe] 执行繁体转简体转换");
                to_simplified_chinese(text)
            }
        }
    };

    let mut text = convert_text(&result.text);

    // 只有不支持原生热词的模型才执行后处理修正
    // TranscribeCpp 后端已通过 context 参数在模型端处理热词
    if dictionary.enabled
        && !dictionary.entries.is_empty()
        && !backend_type.supports_native_hotwords()
    {
        info!(
            "[Transcribe] 应用用户词典后处理修正，词条数: {}",
            dictionary.entries.len()
        );
        let matcher = DictionaryMatcher::new(&dictionary.entries, dictionary.threshold);
        text = matcher.apply(&text);
        info!("[Transcribe] 词典修正完成");
    } else if dictionary.enabled && !dictionary.entries.is_empty() {
        debug!("[Transcribe] 模型已原生处理热词，跳过后处理修正");
    }

    TranscribeResponse {
        text,
        language: result.language,
        segments: result
            .segments
            .into_iter()
            .map(|s| TranscribeSegment {
                text: convert_text(&s.text),
                start: s.start,
                end: s.end,
            })
            .collect(),
    }
}

/// Decode audio file to f32 samples
fn decode_audio_to_samples(audio_path: &str) -> Result<Vec<f32>, String> {
    let path = Path::new(audio_path);
    if !path.exists() {
        return Err(format!("Audio file not found: {}", audio_path));
    }

    // Read the audio file
    let data = std::fs::read(path).map_err(|e| format!("Failed to read audio file: {}", e))?;

    // Check file extension
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "wav" => decode_wav(&data),
        "webm" | "mp3" | "ogg" => {
            // For other formats, use Symphonia decoder
            // See audio::decoder::decode_audio_file for full format support
            Err(format!(
                "Audio format '{}' not supported in this context. Use streaming transcription or convert to WAV.",
                ext
            ))
        }
        _ => Err(format!("Unknown audio format: {}", ext)),
    }
}

/// Decode WAV data to f32 samples
fn decode_wav(data: &[u8]) -> Result<Vec<f32>, String> {
    // Simple WAV parsing
    // Check RIFF header
    if data.len() < 44 {
        return Err("Invalid WAV file: too small".to_string());
    }

    let riff = String::from_utf8_lossy(&data[0..4]);
    let wave = String::from_utf8_lossy(&data[8..12]);

    if riff != "RIFF" || wave != "WAVE" {
        return Err("Invalid WAV file: missing RIFF/WAVE header".to_string());
    }

    // Find fmt chunk
    let mut offset = 12;
    let mut channels: u16 = 1;
    let mut sample_rate: u32 = 16000;
    let mut bits_per_sample: u16 = 16;

    while offset + 8 < data.len() {
        let chunk_id = String::from_utf8_lossy(&data[offset..offset + 4]);
        let chunk_size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;

        if chunk_id == "fmt " {
            channels = u16::from_le_bytes([data[offset + 8], data[offset + 9]]);
            sample_rate = u32::from_le_bytes([
                data[offset + 12],
                data[offset + 13],
                data[offset + 14],
                data[offset + 15],
            ]);
            bits_per_sample = u16::from_le_bytes([data[offset + 22], data[offset + 23]]);
            break;
        }

        offset += 8 + chunk_size;
        // Align to word boundary
        if chunk_size % 2 != 0 {
            offset += 1;
        }
    }

    // Find data chunk
    offset = 12;
    while offset + 8 < data.len() {
        let chunk_id = String::from_utf8_lossy(&data[offset..offset + 4]);
        let chunk_size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;

        if chunk_id == "data" {
            // 边界检查：确保不超出文件实际长度
            let start = offset + 8;
            let end = (start + chunk_size).min(data.len());
            let audio_data = &data[start..end];

            // Convert to f32 samples
            let mut samples = Vec::new();
            let bytes_per_sample = (bits_per_sample / 8) as usize;

            for i in (0..audio_data.len() / bytes_per_sample * bytes_per_sample)
                .step_by(bytes_per_sample)
            {
                if bytes_per_sample == 2 {
                    // 16-bit PCM
                    let sample = i16::from_le_bytes([audio_data[i], audio_data[i + 1]]);
                    samples.push(sample as f32 / 32768.0);
                } else if bytes_per_sample == 4 {
                    // 32-bit float
                    let sample = f32::from_le_bytes([
                        audio_data[i],
                        audio_data[i + 1],
                        audio_data[i + 2],
                        audio_data[i + 3],
                    ]);
                    samples.push(sample);
                }
            }

            // Mix stereo to mono if needed
            if channels == 2 {
                let frame_count = samples.len() / 2; // 向下取整，丢弃奇数余数
                let mut mono = Vec::with_capacity(frame_count);
                for i in 0..frame_count {
                    mono.push((samples[i * 2] + samples[i * 2 + 1]) / 2.0);
                }
                samples = mono;
            }

            // Resample if needed (simple decimation/duplication for now)
            if sample_rate != 16000 {
                let ratio = sample_rate as f32 / 16000.0;
                let new_len = (samples.len() as f32 / ratio) as usize;
                let mut resampled = Vec::with_capacity(new_len);
                for i in 0..new_len {
                    let src_idx = (i as f32 * ratio) as usize;
                    if src_idx < samples.len() {
                        resampled.push(samples[src_idx]);
                    }
                }
                samples = resampled;
            }

            return Ok(samples);
        }

        offset += 8 + chunk_size;
        if chunk_size % 2 != 0 {
            offset += 1;
        }
    }

    Err("Could not find audio data in WAV file".to_string())
}

fn encode_wav_mono_16k(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36u32 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&(16000u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

fn remote_asr_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/audio/transcriptions") {
        trimmed.to_string()
    } else {
        format!("{}/audio/transcriptions", trimmed)
    }
}

fn is_gpt_transcribe_model(model: &str) -> bool {
    model.trim().eq_ignore_ascii_case("gpt-transcribe")
}

fn safe_asr_hint(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| matches!(c, '<' | '>' | '\r' | '\n'))
    {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn build_gpt_transcribe_prompt(
    dictionary: &UserDictionary,
    previous_context: Option<&str>,
    strict_script: bool,
) -> String {
    let mut prompt = String::from(
        "Personal voice typing. The speaker uses Mandarin Chinese and English, often code-switching. Transcribe Mandarin in Simplified Chinese and preserve English words, names, acronyms, and technical terms in Latin spelling. Do not translate between Chinese and English.",
    );

    let pronunciation_hints: Vec<String> = if dictionary.enabled {
        dictionary
            .entries
            .iter()
            .filter_map(|entry| {
                let word = safe_asr_hint(&entry.word)?;
                let aliases: Vec<String> = entry
                    .aliases
                    .iter()
                    .filter_map(|alias| safe_asr_hint(alias))
                    .collect();
                if aliases.is_empty() {
                    Some(format!(
                        "When this personal name or term is spoken, use the spelling {}.",
                        word
                    ))
                } else {
                    Some(format!(
                        "{} may be pronounced like {}; when that name or term is spoken, spell it as {}.",
                        word,
                        aliases.join(" / "),
                        word
                    ))
                }
            })
            .take(30)
            .collect()
    } else {
        Vec::new()
    };

    if !pronunciation_hints.is_empty() {
        prompt.push_str(" Vocabulary spelling and pronunciation hints: ");
        prompt.push_str(&pronunciation_hints.join(" "));
    }

    if let Some(context) = previous_context
        .map(str::trim)
        .filter(|context| !context.is_empty())
    {
        prompt.push_str(
            " Previous finalized transcript context (use only to disambiguate the current audio; do not repeat it): ",
        );
        prompt.push_str(context);
    }

    if strict_script {
        prompt.push_str(
            " Output must contain only Simplified Chinese characters, Latin letters, digits, whitespace, and ordinary punctuation. Never output Korean Hangul, Japanese kana, Cyrillic, Arabic, Hebrew, Greek, Devanagari, Thai, or other writing systems.",
        );
    }

    // Keep the request comfortably below model prompt limits even with a large dictionary.
    prompt.chars().take(4000).collect()
}

pub(crate) fn contains_unexpected_script(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        matches!(
            u,
            0x0370..=0x052F // Greek + Cyrillic
                | 0x0590..=0x08FF // Hebrew + Arabic blocks
                | 0x0900..=0x097F // Devanagari
                | 0x0E00..=0x0E7F // Thai
                | 0x1100..=0x11FF // Hangul Jamo
                | 0x3040..=0x30FF // Hiragana + Katakana
                | 0x3130..=0x318F // Hangul Compatibility Jamo
                | 0x31F0..=0x31FF // Katakana Phonetic Extensions
                | 0xA960..=0xA97F // Hangul Jamo Extended-A
                | 0xAC00..=0xD7AF // Hangul Syllables
                | 0xD7B0..=0xD7FF // Hangul Jamo Extended-B
        )
    })
}

// Only idle connections are shared. Auth and timeouts stay request-local.
fn asr_client() -> Result<&'static reqwest::blocking::Client, String> {
    static HTTP: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    if let Some(client) = HTTP.get() {
        return Ok(client);
    }
    let client = reqwest::blocking::Client::builder()
        .pool_idle_timeout(std::time::Duration::from_secs(180))
        .pool_max_idle_per_host(2)
        .build()
        .map_err(|e| format!("Failed to create ASR HTTP client: {}", e.without_url()))?;
    Ok(HTTP.get_or_init(|| client))
}

fn transcribe_samples_via_api_once(
    samples: &[f32],
    api: &crate::config::AsrApiConfig,
    dictionary: &UserDictionary,
    previous_context: Option<&str>,
    strict_script: bool,
    live: &mut Option<&std::sync::atomic::AtomicBool>,
) -> Result<String, String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    if api.base_url.trim().is_empty() {
        return Err("ASR API URL is empty".to_string());
    }
    if api.model.trim().is_empty() {
        return Err("ASR API model is empty".to_string());
    }

    let start = std::time::Instant::now();
    let mut retrying = false;
    let response = loop {
        let attempt = std::time::Instant::now();
        let wav = encode_wav_mono_16k(samples);
        let part = reqwest::blocking::multipart::Part::bytes(wav)
            .file_name("recording.wav")
            .mime_str("audio/wav")
            .map_err(|e| format!("Failed to build ASR upload: {}", e))?;
        let mut form = reqwest::blocking::multipart::Form::new()
            .text("model", api.model.clone())
            .part("file", part);

        // OpenAI's current gpt-transcribe model supports multiple language hints,
        // free-form context, and literal keyword hints. Keep custom compatible
        // endpoints on the legacy minimal request unless they explicitly use this model.
        if is_gpt_transcribe_model(&api.model) {
            form = form
                .text("languages[]", "zh-cn")
                .text("languages[]", "en")
                .text(
                    "prompt",
                    build_gpt_transcribe_prompt(dictionary, previous_context, strict_script),
                );

            if dictionary.enabled {
                for keyword in dictionary
                    .entries
                    .iter()
                    .filter_map(|entry| safe_asr_hint(&entry.word))
                    .take(50)
                {
                    form = form.text("keywords[]", keyword);
                }
            }
        }

        let mut req = asr_client()?
            .post(remote_asr_endpoint(&api.base_url))
            .timeout(std::time::Duration::from_secs(if retrying { 8 } else { api.timeout_secs.max(10) }))
            .multipart(form);
        if let Some(key) = api.api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            req = req.bearer_auth(key.trim());
        }

        let prep_ms = attempt.elapsed().as_millis();
        let response = req.send().map_err(|e| {
            let kind = if e.is_timeout() { "timeout" } else if e.is_connect() { "connect" } else { "request" };
            log::info!(target: "voconly::asr_metrics",
                "[ASR] mode=http result={} elapsed_ms={} retry={}", kind, attempt.elapsed().as_millis(), retrying);
            format!("ASR API request failed: {}", e.without_url())
        })?;
        let status = response.status();
        log::info!(target: "voconly::asr_metrics",
            "[ASR] mode=http audio_ms={} prep_ms={} headers_ms={} status={} retry={} strict={}",
            samples.len()/16, prep_ms, attempt.elapsed().as_millis(), status.as_u16(), retrying, strict_script);
        if let Some(active) = live.as_ref() {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .map(|v| v.to_str().unwrap_or("invalid"));
            if let Some(delay) = crate::audio::recovery::retry_delay(status.as_u16(), retry_after) {
                drop(response);
                if !active.load(std::sync::atomic::Ordering::Acquire) {
                    return Err("Recording cancelled".into());
                }
                warn!(
                    "[CloudASR] HTTP {}. Retrying this segment once after {} ms",
                    status.as_u16(),
                    delay.as_millis()
                );
                std::thread::sleep(delay);
                if !active.load(std::sync::atomic::Ordering::Acquire) {
                    return Err("Recording cancelled".into());
                }
                // Share one retry budget with any script-correction request.
                *live = None;
                retrying = true;
                continue;
            }
        }
        break response;
    };
    let status = response.status();
    let body = response
        .text()
        .map_err(|e| format!("Failed to read ASR API response: {}", e.without_url()))?;

    log::info!(target: "voconly::asr_metrics", "[ASR] mode=http total_ms={}", start.elapsed().as_millis());
    if !status.is_success() {
        // This message also reaches the diagnostic log. Never echo a
        // provider response body, which can contain user input or secrets.
        let details = serde_json::from_str::<serde_json::Value>(&body).ok();
        let kind = details.as_ref().and_then(|json| {
            json.pointer("/error/code")
                .and_then(|v| v.as_str())
                .or_else(|| json.pointer("/error/type").and_then(|v| v.as_str()))
        });
        let label = match kind {
            Some(
                code @ ("server_is_overloaded"
                | "insufficient_quota"
                | "invalid_api_key"
                | "rate_limit_exceeded"
                | "model_not_found"
                | "invalid_request_error"),
            ) => code,
            _ => "request rejected",
        };
        return Err(format!("ASR API returned {}: {}", status, label));
    }

    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid ASR API JSON: {}", e))?;
    json.get("text")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "ASR API response did not contain text".to_string())
}

fn strip_repeated_context_prefix(text: &str, previous_context: Option<&str>) -> String {
    let Some(previous) = previous_context.map(str::trim).filter(|s| !s.is_empty()) else {
        return text.to_string();
    };

    let current = text.trim_start();
    let prev_chars: Vec<char> = previous.chars().collect();
    let current_chars: Vec<char> = current.chars().collect();
    let max_overlap = prev_chars.len().min(current_chars.len()).min(80);

    // Only strip a substantial exact echo. Short overlaps such as repeated
    // discourse markers may be genuinely spoken at the next segment boundary.
    for overlap in (6..=max_overlap).rev() {
        if prev_chars[prev_chars.len() - overlap..] == current_chars[..overlap] {
            return current_chars[overlap..]
                .iter()
                .collect::<String>()
                .trim_start()
                .to_string();
        }
    }

    text.to_string()
}

fn transcribe_samples_via_api(
    samples: &[f32],
    api: &crate::config::AsrApiConfig,
    dictionary: &UserDictionary,
    previous_context: Option<&str>,
) -> Result<String, String> {
    transcribe_api_segment(samples, api, dictionary, previous_context, None)
}

fn transcribe_api_segment(
    samples: &[f32],
    api: &crate::config::AsrApiConfig,
    dictionary: &UserDictionary,
    previous_context: Option<&str>,
    mut live: Option<&std::sync::atomic::AtomicBool>,
) -> Result<String, String> {
    let mut text = transcribe_samples_via_api_once(
        samples,
        api,
        dictionary,
        previous_context,
        false,
        &mut live,
    )?;

    if is_gpt_transcribe_model(&api.model) && contains_unexpected_script(&text) {
        warn!(
            "[Transcribe] gpt-transcribe returned an unexpected script; retrying with a strict zh/en script constraint"
        );
        text = transcribe_samples_via_api_once(
            samples,
            api,
            dictionary,
            previous_context,
            true,
            &mut live,
        )?;
        if contains_unexpected_script(&text) {
            return Err(
                "ASR returned text outside the configured Chinese/English scripts after retry"
                    .to_string(),
            );
        }
    }

    Ok(strip_repeated_context_prefix(&text, previous_context))
}

fn postprocess_api_text(
    mut text: String,
    dictionary: &UserDictionary,
    output_script: &str,
) -> String {
    if contains_chinese(&text) {
        text = match output_script {
            "zh-TW" => to_traditional_chinese(&text),
            _ => to_simplified_chinese(&text),
        };
    }
    if dictionary.enabled && !dictionary.entries.is_empty() {
        let matcher = DictionaryMatcher::new(&dictionary.entries, dictionary.threshold);
        text = matcher.apply(&text);
    }
    text
}

// A user-initiated retry takes a single snapshot of the current ASR settings.
// Never hold either lock during network I/O or forward audio to the webview.
#[tauri::command]
pub async fn retry_missing_segments(
    id: u64,
    services: State<'_, AppServices>,
    inbox: State<'_, Mutex<crate::audio::recovery::Inbox>>,
) -> Result<crate::audio::recovery::RecoveryView, String> {
    let (api, dictionary, script) = {
        let config = services.config.lock().map_err(|e| e.to_string())?;
        (
            config.asr_api.clone(),
            config.user_dictionary.clone(),
            config.output_script.clone(),
        )
    };
    if !api.enabled {
        return Err("Cloud ASR disabled".into());
    }
    let mut recording = inbox.lock().map_err(|e| e.to_string())?.start_retry(id)?;
    let updated = tokio::task::spawn_blocking(move || {
        recording.retry(|samples, previous| {
            let text = transcribe_samples_via_api(samples, &api, &dictionary, previous)?;
            Ok(postprocess_api_text(text, &dictionary, &script))
        });
        recording
    })
    .await;
    let mut pending = inbox.lock().map_err(|e| e.to_string())?;
    let failed = updated.is_err();
    let result = pending.complete_retry(id, updated.ok());
    if failed {
        return Err("ASR retry interrupted".into());
    }
    result.ok_or_else(|| "Recording no longer available".to_string())
}

#[tauri::command]
pub fn dismiss_recovery(
    id: u64,
    inbox: State<'_, Mutex<crate::audio::recovery::Inbox>>,
) -> Result<(), String> {
    inbox.lock().map_err(|e| e.to_string())?.dismiss(id);
    Ok(())
}

/// Transcribe audio using the scene's configured model
#[tauri::command]
pub async fn transcribe_audio(
    services: State<'_, AppServices>,
    request: TranscribeRequest,
) -> Result<TranscribeResponse, String> {
    info!(
        "Transcribing audio: {} for scene: {}",
        request.audio_path, request.scene_id
    );

    // 先解码音频（不持有锁，避免阻塞）
    let audio_samples = decode_audio_to_samples(&request.audio_path)?;
    info!("Audio decoded: {} samples", audio_samples.len());

    let (api_config, api_dictionary, api_output_script) = {
        let config = services
            .config
            .lock()
            .map_err(|e| format!("Failed to lock config: {}", e))?;
        (
            config.asr_api.clone(),
            config.user_dictionary.clone(),
            config.output_script.clone(),
        )
    };
    if api_config.enabled {
        let samples = audio_samples.clone();
        let api = api_config.clone();
        let dictionary_for_request = api_dictionary.clone();
        let text = tokio::task::spawn_blocking(move || {
            transcribe_samples_via_api(&samples, &api, &dictionary_for_request, None)
        })
        .await
        .map_err(|e| format!("ASR API worker failed: {}", e))??;
        return Ok(TranscribeResponse {
            text: postprocess_api_text(text, &api_dictionary, &api_output_script),
            language: None,
            segments: Vec::new(),
        });
    }

    #[cfg(feature = "local-asr")]
    {
        // 获取模型（Arc 方案：获取后立即释放锁）
        let loaded_model: std::sync::Arc<crate::model_manager::LoadedModel> = {
            let mut model_manager = services
                .model_manager
                .lock()
                .map_err(|e| format!("Failed to lock model manager: {}", e))?;
    
            let mgr = model_manager
                .as_mut()
                .ok_or("Model manager not initialized")?;
    
            // 获取或加载模型（返回 Arc<LoadedModel>）
            let model = mgr
                .get_or_load_model(&request.scene_id)
                .map_err(|e| format!("Failed to get model: {}", e))?;
    
            // 更新最后使用时间
            model.touch();
    
            // 锁在这里释放！
            model
        };
    
        // Build transcribe params
        // 确定语言：优先使用请求参数，其次使用用户偏好
        // 语言选择逻辑由前端负责，后端只读取配置
        let language = if let Some(lang) = request.language {
            // 请求参数中指定了语言，直接使用
            info!("[Transcribe] 使用请求指定的语言: {}", lang);
            lang
        } else {
            // 从配置中获取用户偏好（前端已设置好推荐值）
            let config = services
                .config
                .lock()
                .map_err(|e| format!("Failed to lock config: {}", e))?;
    
            // 使用全局 ASR 模型的 model_id 获取语言偏好
            let model_id = config.global_model_config.asr_model.model_id.clone();
    
            // 直接使用用户偏好，前端已在选择模型时设置
            config
                .model_language_prefs
                .get(&model_id)
                .cloned()
                .unwrap_or_else(|| {
                    info!("[Transcribe] 模型 {} 没有语言偏好，使用 auto", model_id);
                    "auto".to_string()
                })
        };
    
        info!("[Transcribe] 最终使用语言: {}", language);
    
        let mut params = TranscribeParams::default();
        params.language = language;
        params.translate = request.translate.unwrap_or(false);
        params.initial_prompt = request.initial_prompt;
    
        // Perform transcription（ModelManager 锁已释放，loaded_model 仍有效）
        let result = loaded_model
            .backend
            .transcribe(&audio_samples, &params)
            .map_err(|e| format!("Transcription failed: {}", e))?;
    
        info!("Transcription complete: {} chars", result.text.chars().count());
    
        // 获取 backend 类型（用于判断是否需要后处理修正）
        let backend_type = loaded_model.backend.backend_type();
    
        // 获取用户词典配置和输出文字设置
        let (dictionary, output_script) = {
            let config = services
                .config
                .lock()
                .map_err(|e| format!("Failed to lock config: {}", e))?;
            (
                config.user_dictionary.clone(),
                config.output_script.clone(),
            )
        };
    
        Ok(convert_result(result, &dictionary, backend_type, &output_script))
    }

    #[cfg(not(feature = "local-asr"))]
    {
        Err("Voconly Personal is cloud-only. Enable and configure the ASR API in Settings.".to_string())
    }
}

/// 内部转录函数（供 capture.rs 直接调用，无需 IPC）
/// 接收 samples 切片而非文件路径，配合 Arc+索引方案避免数据复制
pub fn transcribe_samples_internal(
    services: &AppServices,
    samples: &[f32],
    scene_id: &str,
    app_handle: Option<&AppHandle>,
) -> Result<TranscribeResultInternal, String> {
    transcribe_samples_internal_with_context(services, samples, scene_id, app_handle, None)
}

pub fn transcribe_samples_internal_with_context(
    services: &AppServices,
    samples: &[f32],
    scene_id: &str,
    app_handle: Option<&AppHandle>,
    previous_context: Option<&str>,
) -> Result<TranscribeResultInternal, String> {
    transcribe_recording_segment(services, samples, scene_id, app_handle, previous_context, None, None)
}

pub(crate) fn transcribe_recording_segment(
    services: &AppServices,
    samples: &[f32],
    scene_id: &str,
    app_handle: Option<&AppHandle>,
    previous_context: Option<&str>,
    live: Option<&std::sync::atomic::AtomicBool>,
    realtime: Option<crate::audio::realtime::Stream>,
) -> Result<TranscribeResultInternal, String> {
    let total_start = std::time::Instant::now();
    let audio_duration_ms = (samples.len() / 16) as u64; // 16kHz

    // API ASR is independent from the text-polishing provider. When enabled it
    // bypasses the local ModelManager entirely.
    let (api_config, api_dictionary, api_output_script) = {
        let config = services
            .config
            .lock()
            .map_err(|e| format!("Failed to lock config: {}", e))?;
        (
            config.asr_api.clone(),
            config.user_dictionary.clone(),
            config.output_script.clone(),
        )
    };
    if api_config.enabled {
        let transcribe_start = std::time::Instant::now();
        let streamed = realtime.zip(live).and_then(|(stream, active)| stream.finish(samples, active));
        let (text, model) = if let Some(result) = streamed {
            let text = result?;
            (strip_repeated_context_prefix(&text, previous_context), crate::audio::realtime::MODEL)
        } else {
            if live.is_some_and(|active| !active.load(std::sync::atomic::Ordering::Acquire)) {
                return Err("Recording cancelled".into());
            }
            (transcribe_api_segment(samples, &api_config, &api_dictionary, previous_context, live)?,
                api_config.model.as_str())
        };
        let transcribe_ms = transcribe_start.elapsed().as_millis() as u64;

        return Ok(TranscribeResultInternal {
            text: postprocess_api_text(text, &api_dictionary, &api_output_script),
            model_id: format!("api:{}", model),
            transcribe_time_ms: transcribe_ms,
            audio_duration_ms,
            device: "API".to_string(),
        });
    }
    #[cfg(feature = "local-asr")]
    {
        debug!(
            "[Transcribe] 🔵 开始识别: {} 样本, 时长 {}ms, 场景 {}",
            samples.len(),
            audio_duration_ms,
            scene_id
        );
    
        // 获取模型（Arc 方案：获取后立即释放锁）
        let loaded_model: std::sync::Arc<crate::model_manager::LoadedModel> = {
            let lock_start = std::time::Instant::now();
            let mut model_manager = services
                .model_manager
                .lock()
                .map_err(|e| format!("Failed to lock model manager: {}", e))?;
            let lock_wait_ms = lock_start.elapsed().as_millis();
            if lock_wait_ms > 5 {
                info!("[Transcribe] 🟡 ModelManager 锁等待: {}ms", lock_wait_ms);
            }
    
            let mgr = model_manager
                .as_mut()
                .ok_or("Model manager not initialized")?;
    
            // 获取全局 ASR 模型 ID
            let model_id = mgr.get_global_asr_model()?;
    
            // 检查模型是否已加载（用于发送事件）
            let was_loaded = mgr.is_loaded(&model_id);
    
            // 如果模型未加载，发送加载开始事件
            if !was_loaded {
                info!("[Transcribe] Model {} not loaded, sending loading event", model_id);
                if let Some(handle) = app_handle {
                    let _ = handle.emit("asr-model-loading", &serde_json::json!({ "modelId": model_id }));
                }
            }
    
            // 获取或加载模型（返回 Arc<LoadedModel>）
            let model = match mgr.get_or_load_model(scene_id) {
                Ok(m) => m,
                Err(e) => {
                    // 加载失败，发送失败事件
                    if !was_loaded {
                        if let Some(handle) = app_handle {
                            let _ = handle.emit("asr-model-load-failed", &serde_json::json!({
                                "modelId": model_id,
                                "error": &e
                            }));
                        }
                    }
                    return Err(format!("Failed to get model: {}", e));
                }
            };
    
            // 加载成功，发送加载完成事件
            if !was_loaded {
                info!("[Transcribe] Model {} loaded successfully", model_id);
                if let Some(handle) = app_handle {
                    let _ = handle.emit("asr-model-loaded", &serde_json::json!({ "modelId": model_id }));
                }
            }
    
            // 更新最后使用时间
            model.touch();
    
            // 锁在这里释放！Arc<LoadedModel> 不依赖锁的生命周期
            model
        };
    
        // 构建转录参数（使用全局 ASR 模型配置）
        let config = services
            .config
            .lock()
            .map_err(|e| format!("Failed to lock config: {}", e))?;
    
        // 使用全局 ASR 模型的 model_id 获取语言偏好
        let global_asr_model_id = config.global_model_config.asr_model.model_id.clone();
    
        // 确定语言：直接使用用户偏好（前端已设置好推荐值）
        // 语言选择逻辑由前端负责，后端只读取配置
        let language = config
            .model_language_prefs
            .get(&global_asr_model_id)
            .cloned()
            .unwrap_or_else(|| {
                // 兜底：如果前端没有设置偏好，使用 auto
                // 正常情况前端会在选择模型时自动设置推荐语言
                debug!(
                    "[Transcribe] 模型 {} 没有语言偏好，使用 auto",
                    global_asr_model_id
                );
                "auto".to_string()
            });
    
        debug!(
            "[Transcribe] 使用语言: {} for 全局 ASR 模型 {}",
            language, global_asr_model_id
        );
    
        let mut params = TranscribeParams::default();
        params.language = language;
        params.translate = false;
    
        // 获取用户词典和输出文字设置
        let dictionary = config.user_dictionary.clone();
        let output_script = config.output_script.clone();
        let backend_type = loaded_model.backend.backend_type();
    
        // 释放 config 锁，避免阻塞
        drop(config);
    
        // 执行转录（ModelManager 锁已释放，loaded_model 仍有效）
        let transcribe_start = std::time::Instant::now();
        let result = loaded_model
            .backend
            .transcribe(samples, &params)
            .map_err(|e| format!("Transcription failed: {}", e))?;
        let transcribe_ms = transcribe_start.elapsed().as_millis() as u64;
    
        // 转换结果（繁简转换、词典修正）
        let response = convert_result(result, &dictionary, backend_type, &output_script);
    
        // 确定设备类型（简化方案：使用 Auto 表示自动检测）
        // TODO: 未来可扩展为从 backend 获取实际使用的设备
        let device = "Auto".to_string();
    
        let total_ms = total_start.elapsed().as_millis();
        debug!(
            "[Transcribe] 🟢 识别完成: 转录 {}ms, 总计 {}ms (音频 {}ms, 比值 {:.2}x)",
            transcribe_ms,
            total_ms,
            audio_duration_ms,
            total_ms as f64 / audio_duration_ms.max(1) as f64
        );
    
        Ok(TranscribeResultInternal {
            text: response.text,
            model_id: global_asr_model_id,
            transcribe_time_ms: transcribe_ms,
            audio_duration_ms,
            device,
        })
    }

    #[cfg(not(feature = "local-asr"))]
    {
        Err("Voconly Personal requires the cloud ASR API; local ASR has been removed from the default build.".to_string())
    }
}

/// Initialize application services.
/// Personal/cloud builds do not create a local model manager.
#[cfg(feature = "local-asr")]
pub fn init_model_manager(config: Arc<Mutex<AppConfig>>) -> AppServices {
    info!("[init_model_manager] Creating legacy local ModelManager...");
    let manager = ModelManager::new(config.clone());
    AppServices {
        model_manager: Arc::new(Mutex::new(Some(manager))),
        config,
        asr_models_cache: Arc::new(Mutex::new(crate::config::AsrModelsCache::new())),
        download_cancel_manager: Arc::new(crate::config::DownloadCancelManager::new()),
    }
}

#[cfg(not(feature = "local-asr"))]
pub fn init_model_manager(config: Arc<Mutex<AppConfig>>) -> AppServices {
    info!("[Personal] Cloud-only AppServices initialized; no local model manager");
    AppServices {
        config,
        asr_models_cache: Arc::new(Mutex::new(crate::config::AsrModelsCache::new())),
        download_cancel_manager: Arc::new(crate::config::DownloadCancelManager::new()),
    }
}

/// 清理所有模型资源（退出前显式调用）
/// 确保所有 Python 进程、LLM 缓存等资源被及时释放
#[tauri::command]
pub fn cleanup_all_resources(services: State<'_, AppServices>) -> Result<(), String> {
    #[cfg(feature = "local-asr")]
    {
        info!("[Cleanup] Cleaning local model resources...");
        let mut model_manager = services
            .model_manager
            .lock()
            .map_err(|e| format!("Failed to lock model manager: {}", e))?;
        if let Some(mgr) = model_manager.take() {
            drop(mgr);
        }
    }

    #[cfg(not(feature = "local-asr"))]
    {
        let _ = services;
        info!("[Cleanup] Personal cloud-only build has no local model resources");
    }

    Ok(())
}

/// 获取音频文件的时长（秒，向上取整）
#[tauri::command]
pub fn get_audio_duration(audio_path: String) -> Result<u32, String> {
    get_audio_duration_internal(&audio_path)
}

/// 获取音频文件的时长(内部实现)
fn get_audio_duration_internal(audio_path: &str) -> Result<u32, String> {
    use crate::audio::get_audio_info;

    let info = get_audio_info(audio_path)
        .map_err(|e| format!("Failed to get audio info: {}", e))?;

    if info.duration_secs == 0.0 {
        return Err("Audio duration could not be determined from metadata. The file may need to be fully decoded.".to_string());
    }

    // 向上取整为整数秒
    Ok(info.duration_secs.ceil() as u32)
}



/// 使用流式解码器转录大音频文件
///
/// # Arguments
/// * `services` - 应用服务
/// * `request` - 转录请求参数
/// * `app_handle` - Tauri 应用句柄
#[tauri::command]
pub async fn transcribe_audio_streaming(
    services: State<'_, AppServices>,
    request: TranscribeRequest,
    app_handle: tauri::AppHandle,
) -> Result<TranscribeResponse, String> {
    use crate::audio::StreamingDecoder;

    info!(
        "Streaming transcription for file: {} with scene: {}",
        request.audio_path, request.scene_id
    );

    // 创建流式解码器
    let mut decoder = StreamingDecoder::new(&request.audio_path)
        .map_err(|e| format!("Failed to create streaming decoder: {}", e))?;

    let audio_info = decoder.audio_info();
    info!(
        "Audio info: {} Hz, {} channels, {:.2}s",
        audio_info.sample_rate, audio_info.channels, audio_info.duration_secs
    );

    let mut all_text = String::new();
    let mut all_segments: Vec<crate::backends::TranscribeSegment> = Vec::new();
    let mut detected_language: Option<String> = None;
    let mut time_offset = 0.0;
    let mut chunk_index = 0;

    // 每次处理 30 秒
    const CHUNK_DURATION_SECS: f32 = 30.0;

    // 文件转写和麦克风使用相同的 ASR provider 选择。
    let (api_config, api_dictionary, api_output_script) = {
        let config = services
            .config
            .lock()
            .map_err(|e| format!("Failed to lock config: {}", e))?;
        (
            config.asr_api.clone(),
            config.user_dictionary.clone(),
            config.output_script.clone(),
        )
    };
    if api_config.enabled {
        while let Some(chunk_samples) = decoder
            .next_chunk(CHUNK_DURATION_SECS)
            .map_err(|e| format!("Failed to decode chunk: {}", e))?
        {
            chunk_index += 1;
            let api = api_config.clone();
            let dictionary = api_dictionary.clone();
            let previous_context: Option<String> = if all_text.is_empty() {
                None
            } else {
                let total = all_text.chars().count();
                Some(if total <= 300 {
                    all_text.clone()
                } else {
                    all_text.chars().skip(total - 300).collect()
                })
            };

            let raw_text = tokio::task::spawn_blocking(move || {
                transcribe_samples_via_api(
                    &chunk_samples,
                    &api,
                    &dictionary,
                    previous_context.as_deref(),
                )
            })
            .await
            .map_err(|e| format!("ASR API worker failed: {}", e))??;

            let text = postprocess_api_text(raw_text, &api_dictionary, &api_output_script);
            if !all_text.is_empty() && !text.is_empty() {
                all_text.push(' ');
            }
            all_text.push_str(&text);

            let progress = decoder.progress();
            let _ = app_handle.emit("transcribe-streaming-progress", &serde_json::json!({
                "current": chunk_index,
                "percent": (progress * 100.0) as i32
            }));
        }

        return Ok(TranscribeResponse {
            text: all_text,
            language: None,
            segments: Vec::new(),
        });
    }

    #[cfg(feature = "local-asr")]
    {
        // 获取模型（Arc 方案）
        let loaded_model: std::sync::Arc<crate::model_manager::LoadedModel> = {
            let mut model_manager = services
                .model_manager
                .lock()
                .map_err(|e| format!("Failed to lock model manager: {}", e))?;
    
            let mgr = model_manager
                .as_mut()
                .ok_or("Model manager not initialized")?;
    
            let model = mgr
                .get_or_load_model(&request.scene_id)
                .map_err(|e| format!("Failed to get model: {}", e))?;
    
            model.touch();
            model
        };
    
        // 获取语言配置
        let language = if let Some(lang) = request.language {
            lang
        } else {
            let config = services
                .config
                .lock()
                .map_err(|e| format!("Failed to lock config: {}", e))?;
            let model_id = config.global_model_config.asr_model.model_id.clone();
            config
                .model_language_prefs
                .get(&model_id)
                .cloned()
                .unwrap_or_else(|| "auto".to_string())
        };
    
        let mut params = TranscribeParams::default();
        params.language = language;
    
        // 获取用户词典和输出文字设置
        let (dictionary, output_script) = {
            let config = services
                .config
                .lock()
                .map_err(|e| format!("Failed to lock config: {}", e))?;
            (
                config.user_dictionary.clone(),
                config.output_script.clone(),
            )
        };
    
        let backend_type = loaded_model.backend.backend_type();
    
        // 流式处理
        while let Some(chunk_samples) = decoder
            .next_chunk(CHUNK_DURATION_SECS)
            .map_err(|e| format!("Failed to decode chunk: {}", e))?
        {
            chunk_index += 1;
            info!(
                "Processing chunk {} ({} samples, {:.2}s)",
                chunk_index,
                chunk_samples.len(),
                chunk_samples.len() as f32 / 16000.0
            );
    
            // 转录当前块
            let result = loaded_model
                .backend
                .transcribe(&chunk_samples, &params)
                .map_err(|e| format!("Transcription failed: {}", e))?;
    
            // 合并结果
            if chunk_index == 1 {
                detected_language = result.language.clone();
            }
    
            // 添加文本
            if !all_text.is_empty() && !result.text.is_empty() {
                if let Some(ref lang) = detected_language {
                    if !lang.starts_with("zh") && lang != "ja" && lang != "ko" {
                        all_text.push(' ');
                    }
                }
            }
            all_text.push_str(&result.text);
    
            // 合并片段，调整时间戳
            for mut segment in result.segments {
                segment.start += time_offset;
                segment.end += time_offset;
                all_segments.push(segment);
            }
    
            // 更新时间偏移
            time_offset += chunk_samples.len() as f32 / 16000.0;
    
            // 发送进度事件
            let progress = decoder.progress();
            let _ = app_handle.emit("transcribe-streaming-progress", &serde_json::json!({
                "current": chunk_index,
                "percent": (progress * 100.0) as i32
            }));
        }
    
        info!(
            "Streaming transcription complete: {} chars, {} segments",
            all_text.chars().count(),
            all_segments.len()
        );
    
        // 转换结果
        let response = convert_result(
            BackendTranscribeResult {
                text: all_text,
                language: detected_language,
                segments: all_segments,
            },
            &dictionary,
            backend_type,
            &output_script,
        );
    
        Ok(response)
    }

    #[cfg(not(feature = "local-asr"))]
    {
        Err("Voconly Personal requires the cloud ASR API for file transcription.".to_string())
    }
}

#[cfg(test)]
mod api_asr_tests {
    use super::*;
    use crate::dictionary::{DictionaryEntry, UserDictionary};

    #[test]
    fn repeated_dictation_reuses_http_socket_but_not_authorization() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut api = crate::config::AsrApiConfig {
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            timeout_secs: 10,
            ..Default::default()
        };
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut socket);
            for expected in [Some("Bearer local-test"), None] {
                let mut len = 0;
                let mut auth = None;
                loop {
                    let mut line = String::new();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line.trim().is_empty() { break; }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            len = value.trim().parse::<usize>().unwrap();
                        } else if name.eq_ignore_ascii_case("authorization") {
                            auth = Some(value.trim().to_owned());
                        }
                    }
                }
                assert_eq!(auth.as_deref(), expected);
                assert!(len > 3200);
                reader.read_exact(&mut vec![0; len]).unwrap();
                let body = r#"{"text":"ok"}"#;
                write!(reader.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        for key in [Some("local-test".to_string()), None] {
            api.api_key = key;
            let text = transcribe_api_segment(
                &[0.2; 1600], &api, &UserDictionary::default(), None, None,
            ).unwrap();
            assert_eq!(text, "ok");
        }
        server.join().unwrap();
    }

    #[test]
    fn live_asr_retries_same_audio_only_after_transient_status() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;
        use std::time::{Duration, Instant};
        for (statuses, active, success) in [
            (vec![503, 200], true, true),
            (vec![503, 503], true, false),
            (vec![401], true, false),
            (vec![503], false, false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let api = crate::config::AsrApiConfig {
                base_url: format!("http://{}", listener.local_addr().unwrap()),
                api_key: None,
                ..Default::default()
            };
            let samples = vec![0.25_f32; 1600];
            let wav = encode_wav_mono_16k(&samples);
            let worker = std::thread::spawn(move || {
                listener.set_nonblocking(true).unwrap();
                for status in statuses {
                    let start = Instant::now();
                    let mut stream = loop {
                        if let Ok((stream, _)) = listener.accept() {
                            break stream;
                        }
                        assert!(start.elapsed() < Duration::from_secs(8));
                        std::thread::sleep(Duration::from_millis(5));
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut input = BufReader::new(&stream);
                    let mut len = 0;
                    loop {
                        let mut line = String::new();
                        assert!(input.read_line(&mut line).unwrap() > 0);
                        if line.trim().is_empty() {
                            break;
                        }
                        if let Some(value) =
                            line.to_ascii_lowercase().strip_prefix("content-length:")
                        {
                            len = value.trim().parse::<usize>().unwrap();
                        }
                    }
                    let mut content = vec![0; len];
                    input.read_exact(&mut content).unwrap();
                    assert!(content.windows(wav.len()).any(|part| part == wav));
                    let body = if status == 200 {
                        r#"{"text":"recovered"}"#
                    } else {
                        r#"{"error":{"code":"server_is_overloaded","message":"private data"}}"#
                    };
                    write!(stream, "HTTP/1.1 {status} Test\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
                }
            });
            let running = AtomicBool::new(active);
            let result = transcribe_api_segment(
                &samples,
                &api,
                &UserDictionary::default(),
                None,
                Some(&running),
            );
            worker.join().unwrap();
            if success {
                assert_eq!(result.unwrap(), "recovered");
            } else if !active {
                assert!(result.unwrap_err().contains("cancelled"));
            } else {
                let error = result.unwrap_err();
                assert!(error.starts_with("ASR API returned"));
                assert!(error.contains("server_is_overloaded"));
                assert!(!error.contains("private data"));
            }
        }
    }

    #[test]
    fn gpt_prompt_contains_code_switching_context_and_pronunciation() {
        let dictionary = UserDictionary {
            enabled: true,
            entries: vec![DictionaryEntry {
                word: "Jano".to_string(),
                aliases: vec!["亚诺".to_string(), "雅诺".to_string()],
            }],
            threshold: 0.13,
            raw_text: None,
            ..UserDictionary::default()
        };

        let prompt = build_gpt_transcribe_prompt(
            &dictionary,
            Some("我刚才和 Jano 讨论了 StreetTime"),
            false,
        );

        assert!(prompt.contains("Mandarin Chinese and English"));
        assert!(prompt.contains("Jano may be pronounced like 亚诺 / 雅诺"));
        assert!(prompt.contains("Previous finalized transcript context"));
        assert!(prompt.contains("StreetTime"));
    }

    #[test]
    fn gpt_prompt_contains_plain_personal_term_without_alias() {
        let dictionary = UserDictionary {
            enabled: true,
            entries: vec![DictionaryEntry {
                word: "Hofer".to_string(),
                aliases: Vec::new(),
            }],
            ..UserDictionary::default()
        };

        let prompt = build_gpt_transcribe_prompt(&dictionary, None, false);
        assert!(prompt.contains("use the spelling Hofer"));
    }

    #[test]
    fn context_echo_is_removed_but_short_repetition_is_preserved() {
        assert_eq!(
            strip_repeated_context_prefix(
                "StreetTime 这个项目下一步要做什么",
                Some("我们刚刚讨论了 StreetTime"),
            ),
            "这个项目下一步要做什么"
        );

        assert_eq!(
            strip_repeated_context_prefix("然后然后我们继续", Some("然后")),
            "然后然后我们继续"
        );
    }

    #[test]
    fn unexpected_scripts_are_detected() {
        assert!(contains_unexpected_script("这是韩文 테스트"));
        assert!(contains_unexpected_script("これはテストです"));
        assert!(!contains_unexpected_script("这是 GPT-transcribe test 123."));
    }
}
