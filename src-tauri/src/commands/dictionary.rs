//! 用户词典 Tauri 命令

use crate::config::AppServices;
use crate::dictionary::{
    detect_correction, DictionaryEntry, DictionaryLearningMetadata, DictionarySuggestion,
    UserDictionary,
};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

const MAX_DICTIONARY_SUGGESTIONS: usize = 100;
const MAX_IGNORED_SUGGESTIONS: usize = 500;

fn suggestion_key(word: &str, alias: &str) -> String {
    format!("{}\0{}", word.trim().to_lowercase(), alias.trim().to_lowercase())
}

fn ignored_word_key(word: &str) -> String {
    format!("{}\0*", word.trim().to_lowercase())
}

fn persist_config(config: &crate::config::AppConfig) -> Result<(), String> {
    let config_path = crate::config::get_config_path()?;
    let content = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;
    std::fs::write(&config_path, content).map_err(|e| format!("Failed to write config: {}", e))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptiveLearningResult {
    /// ignored | suggested | learned | updated
    pub status: String,
    pub word: Option<String>,
    pub alias: Option<String>,
    pub confidence: Option<f32>,
}

/// 获取用户词典
#[tauri::command]
pub fn get_user_dictionary(services: State<'_, AppServices>) -> Result<UserDictionary, String> {
    let config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;
    Ok(config.user_dictionary.clone())
}

/// 保存用户词典
#[tauri::command]
pub fn save_user_dictionary(
    services: State<'_, AppServices>,
    mut dictionary: UserDictionary,
) -> Result<UserDictionary, String> {
    log::info!(
        "[Dictionary] Saving dictionary, enabled: {}, entries: {}, auto_learn: {}",
        dictionary.enabled,
        dictionary.entries.len(),
        dictionary.auto_learn
    );

    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    // If the user manually removes an auto-learned term, treat that as an
    // explicit rejection. Otherwise the learner could add the same term back
    // a few dictations later.
    for previous in &config.user_dictionary.entries {
        let key = previous.word.to_lowercase();
        let was_auto = config
            .user_dictionary
            .learning_metadata
            .get(&key)
            .is_some_and(|meta| meta.source == "auto");
        let still_present = dictionary
            .entries
            .iter()
            .any(|entry| entry.word.eq_ignore_ascii_case(&previous.word));
        if was_auto && !still_present {
            let ignored = ignored_word_key(&previous.word);
            if !dictionary.ignored_suggestions.contains(&ignored) {
                dictionary.ignored_suggestions.push(ignored);
            }
        }
    }
    if dictionary.ignored_suggestions.len() > MAX_IGNORED_SUGGESTIONS {
        let remove = dictionary.ignored_suggestions.len() - MAX_IGNORED_SUGGESTIONS;
        dictionary.ignored_suggestions.drain(0..remove);
    }

    config.user_dictionary = dictionary;
    persist_config(&config)?;

    log::info!("[Dictionary] Dictionary saved successfully");
    Ok(config.user_dictionary.clone())
}

/// 添加词典词条
#[tauri::command]
pub fn add_dictionary_entry(
    services: State<'_, AppServices>,
    entry: DictionaryEntry,
) -> Result<(), String> {
    log::info!("[Dictionary] Adding entry: {}", entry.word);

    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    if config
        .user_dictionary
        .entries
        .iter()
        .any(|e| e.word.eq_ignore_ascii_case(&entry.word))
    {
        return Err(format!("Entry '{}' already exists", entry.word));
    }

    config
        .user_dictionary
        .learning_metadata
        .entry(entry.word.to_lowercase())
        .or_insert_with(|| DictionaryLearningMetadata {
            source: "manual".to_string(),
            confidence: 1.0,
            seen_count: 1,
            correction_count: 0,
            last_seen_at: now_ms(),
        });
    config.user_dictionary.entries.push(entry);
    persist_config(&config)
}

/// 删除词典词条
#[tauri::command]
pub fn remove_dictionary_entry(
    services: State<'_, AppServices>,
    word: String,
) -> Result<(), String> {
    log::info!("[Dictionary] Removing entry: {}", word);

    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    let original_len = config.user_dictionary.entries.len();
    config
        .user_dictionary
        .entries
        .retain(|e| !e.word.eq_ignore_ascii_case(&word));

    if config.user_dictionary.entries.len() == original_len {
        return Err(format!("Entry '{}' not found", word));
    }

    config
        .user_dictionary
        .learning_metadata
        .remove(&word.to_lowercase());
    persist_config(&config)
}

/// Learn from one localized raw-ASR -> finalized-text correction.
///
/// Broad LLM rewrites are filtered out by detect_correction. A very strong
/// casing/spacing normalization can be learned immediately; ordinary spelling
/// fixes require repeated evidence before automatic promotion.
#[tauri::command]
pub fn learn_dictionary_correction(
    services: State<'_, AppServices>,
    raw_text: String,
    final_text: String,
) -> Result<AdaptiveLearningResult, String> {
    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    if !config.user_dictionary.enabled || !config.user_dictionary.auto_learn {
        return Ok(AdaptiveLearningResult {
            status: "ignored".to_string(),
            word: None,
            alias: None,
            confidence: None,
        });
    }

    let Some(candidate) = detect_correction(&raw_text, &final_text) else {
        return Ok(AdaptiveLearningResult {
            status: "ignored".to_string(),
            word: None,
            alias: None,
            confidence: None,
        });
    };

    let ignored_key = suggestion_key(&candidate.preferred, &candidate.alias);
    let ignored_word = ignored_word_key(&candidate.preferred);
    if config
        .user_dictionary
        .ignored_suggestions
        .iter()
        .any(|value| value == &ignored_key || value == &ignored_word)
    {
        return Ok(AdaptiveLearningResult {
            status: "ignored".to_string(),
            word: Some(candidate.preferred),
            alias: Some(candidate.alias),
            confidence: Some(candidate.confidence),
        });
    }

    let preferred_key = candidate.preferred.to_lowercase();
    if let Some(entry) = config
        .user_dictionary
        .entries
        .iter_mut()
        .find(|entry| entry.word.eq_ignore_ascii_case(&candidate.preferred))
    {
        if entry.word != candidate.alias
            && !entry.aliases.iter().any(|alias| alias == &candidate.alias)
        {
            entry.aliases.push(candidate.alias.clone());
        }

        let metadata = config
            .user_dictionary
            .learning_metadata
            .entry(preferred_key)
            .or_insert_with(|| DictionaryLearningMetadata {
                source: "manual".to_string(),
                confidence: candidate.confidence,
                seen_count: 0,
                correction_count: 0,
                last_seen_at: 0,
            });
        metadata.seen_count = metadata.seen_count.saturating_add(1);
        metadata.correction_count = metadata.correction_count.saturating_add(1);
        metadata.confidence = metadata.confidence.max(candidate.confidence);
        metadata.last_seen_at = now_ms();
        persist_config(&config)?;

        return Ok(AdaptiveLearningResult {
            status: "updated".to_string(),
            word: Some(candidate.preferred),
            alias: Some(candidate.alias),
            confidence: Some(candidate.confidence),
        });
    }

    let now = now_ms();
    let mut correction_count = 1u32;
    if let Some(existing) = config
        .user_dictionary
        .suggestions
        .iter_mut()
        .find(|item| item.word.eq_ignore_ascii_case(&candidate.preferred))
    {
        if !existing.aliases.iter().any(|alias| alias == &candidate.alias) {
            existing.aliases.push(candidate.alias.clone());
        }
        existing.correction_count = existing.correction_count.saturating_add(1);
        existing.confidence = existing.confidence.max(candidate.confidence);
        existing.last_seen_at = now;
        correction_count = existing.correction_count;
    } else {
        config.user_dictionary.suggestions.push(DictionarySuggestion {
            word: candidate.preferred.clone(),
            aliases: vec![candidate.alias.clone()],
            confidence: candidate.confidence,
            correction_count: 1,
            last_seen_at: now,
        });
    }

    // Keep speculative learning bounded so long-running use cannot inflate the
    // config indefinitely.
    config
        .user_dictionary
        .suggestions
        .sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
    config
        .user_dictionary
        .suggestions
        .truncate(MAX_DICTIONARY_SUGGESTIONS);

    // Strong structural/technical normalization can be learned immediately.
    // Medium-confidence spelling fixes need repeated evidence; lower-confidence
    // title-case fixes such as Hoffer -> Hofer need three observations.
    let required_count = if candidate.confidence >= 0.90 { 2 } else { 3 };
    let should_promote = candidate.confidence >= 0.97 || correction_count >= required_count;
    if should_promote {
        config
            .user_dictionary
            .suggestions
            .retain(|item| !item.word.eq_ignore_ascii_case(&candidate.preferred));
        config.user_dictionary.entries.push(DictionaryEntry {
            word: candidate.preferred.clone(),
            aliases: vec![candidate.alias.clone()],
        });
        config.user_dictionary.learning_metadata.insert(
            preferred_key,
            DictionaryLearningMetadata {
                source: "auto".to_string(),
                confidence: candidate.confidence,
                seen_count: correction_count,
                correction_count,
                last_seen_at: now,
            },
        );
        persist_config(&config)?;
        log::info!(
            "[Dictionary] Auto-learned '{}' from alias '{}' (confidence={:.2}, count={})",
            candidate.preferred,
            candidate.alias,
            candidate.confidence,
            correction_count
        );

        return Ok(AdaptiveLearningResult {
            status: "learned".to_string(),
            word: Some(candidate.preferred),
            alias: Some(candidate.alias),
            confidence: Some(candidate.confidence),
        });
    }

    persist_config(&config)?;
    Ok(AdaptiveLearningResult {
        status: "suggested".to_string(),
        word: Some(candidate.preferred),
        alias: Some(candidate.alias),
        confidence: Some(candidate.confidence),
    })
}

#[tauri::command]
pub fn accept_dictionary_suggestion(
    services: State<'_, AppServices>,
    word: String,
) -> Result<UserDictionary, String> {
    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    let index = config
        .user_dictionary
        .suggestions
        .iter()
        .position(|item| item.word.eq_ignore_ascii_case(&word))
        .ok_or_else(|| format!("Suggestion '{}' not found", word))?;
    let suggestion = config.user_dictionary.suggestions.remove(index);

    if let Some(existing) = config
        .user_dictionary
        .entries
        .iter_mut()
        .find(|entry| entry.word.eq_ignore_ascii_case(&suggestion.word))
    {
        for alias in &suggestion.aliases {
            if !existing.aliases.iter().any(|value| value == alias) {
                existing.aliases.push(alias.clone());
            }
        }
    } else {
        config.user_dictionary.entries.push(DictionaryEntry {
            word: suggestion.word.clone(),
            aliases: suggestion.aliases.clone(),
        });
    }

    config.user_dictionary.learning_metadata.insert(
        suggestion.word.to_lowercase(),
        DictionaryLearningMetadata {
            source: "auto".to_string(),
            confidence: suggestion.confidence,
            seen_count: suggestion.correction_count.max(1),
            correction_count: suggestion.correction_count.max(1),
            last_seen_at: now_ms(),
        },
    );
    persist_config(&config)?;
    Ok(config.user_dictionary.clone())
}

#[tauri::command]
pub fn ignore_dictionary_suggestion(
    services: State<'_, AppServices>,
    word: String,
) -> Result<UserDictionary, String> {
    let mut config = services
        .config
        .lock()
        .map_err(|e| format!("Failed to lock config: {}", e))?;

    let mut ignored = vec![ignored_word_key(&word)];
    config.user_dictionary.suggestions.retain(|item| {
        if item.word.eq_ignore_ascii_case(&word) {
            for alias in &item.aliases {
                ignored.push(suggestion_key(&item.word, alias));
            }
            false
        } else {
            true
        }
    });
    for key in ignored {
        if !config.user_dictionary.ignored_suggestions.contains(&key) {
            config.user_dictionary.ignored_suggestions.push(key);
        }
    }
    if config.user_dictionary.ignored_suggestions.len() > MAX_IGNORED_SUGGESTIONS {
        let remove = config.user_dictionary.ignored_suggestions.len() - MAX_IGNORED_SUGGESTIONS;
        config.user_dictionary.ignored_suggestions.drain(0..remove);
    }
    persist_config(&config)?;
    Ok(config.user_dictionary.clone())
}
