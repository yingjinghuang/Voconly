//! 用户词典配置结构

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 单个词典词条
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryEntry {
    /// 词汇
    pub word: String,
    /// 别名/变体（可选，用于匹配时优先考虑）
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// 自动学习词典条目的内部元数据。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryLearningMetadata {
    /// manual | auto
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default)]
    pub seen_count: u32,
    #[serde(default)]
    pub correction_count: u32,
    #[serde(default)]
    pub last_seen_at: u64,
}

/// 尚未达到自动加入阈值的候选词。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionarySuggestion {
    pub word: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default)]
    pub correction_count: u32,
    #[serde(default)]
    pub last_seen_at: u64,
}

/// 用户词典配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDictionary {
    /// 是否启用词典修正
    #[serde(default)]
    pub enabled: bool,
    /// 词典词条列表
    #[serde(default)]
    pub entries: Vec<DictionaryEntry>,
    /// 匹配阈值 (0.0-1.0)，越小越严格
    #[serde(default = "default_threshold")]
    pub threshold: f32,
    /// 原始输入文本（用于前端展示，保留用户格式）
    #[serde(default)]
    pub raw_text: Option<String>,
    /// 根据高置信度纠正自动学习个人词汇。
    #[serde(default = "default_true")]
    pub auto_learn: bool,
    /// 仅存储学习来源/置信度等元数据；词条本体仍在 entries 中。
    #[serde(default)]
    pub learning_metadata: HashMap<String, DictionaryLearningMetadata>,
    /// 尚未达到自动加入阈值的候选词。
    #[serde(default)]
    pub suggestions: Vec<DictionarySuggestion>,
    /// 用户明确忽略过的候选 key（preferred\0alias），避免反复提示。
    #[serde(default)]
    pub ignored_suggestions: Vec<String>,
}

fn default_threshold() -> f32 {
    0.13
}

fn default_true() -> bool {
    true
}

impl Default for UserDictionary {
    fn default() -> Self {
        Self {
            enabled: false,
            entries: Vec::new(),
            threshold: default_threshold(),
            raw_text: None,
            auto_learn: true,
            learning_metadata: HashMap::new(),
            suggestions: Vec::new(),
            ignored_suggestions: Vec::new(),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_dictionary_defaults_adaptive_fields() {
        let dictionary: UserDictionary = serde_json::from_str(
            r#"{
                "enabled": true,
                "entries": [{"word": "Hofer", "aliases": []}],
                "threshold": 0.13
            }"#,
        )
        .unwrap();

        assert!(dictionary.auto_learn);
        assert!(dictionary.learning_metadata.is_empty());
        assert!(dictionary.suggestions.is_empty());
        assert!(dictionary.ignored_suggestions.is_empty());
        assert_eq!(dictionary.entries[0].word, "Hofer");
    }

    #[test]
    fn adaptive_dictionary_round_trips_metadata() {
        let mut dictionary = UserDictionary::default();
        dictionary.enabled = true;
        dictionary.entries.push(DictionaryEntry {
            word: "DINOv3".to_string(),
            aliases: vec!["Dino V3".to_string()],
        });
        dictionary.learning_metadata.insert(
            "dinov3".to_string(),
            DictionaryLearningMetadata {
                source: "auto".to_string(),
                confidence: 0.98,
                seen_count: 2,
                correction_count: 2,
                last_seen_at: 123,
            },
        );

        let json = serde_json::to_string(&dictionary).unwrap();
        let restored: UserDictionary = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.entries[0].word, "DINOv3");
        assert_eq!(restored.learning_metadata["dinov3"].source, "auto");
        assert_eq!(restored.learning_metadata["dinov3"].correction_count, 2);
    }
}
