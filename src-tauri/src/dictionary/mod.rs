//! 用户词典模块
//! 提供语音识别结果的后处理修正功能

mod config;
mod matcher;
mod learning;

pub use config::{DictionaryEntry, DictionaryLearningMetadata, DictionarySuggestion, UserDictionary};
pub use learning::{detect_correction, CorrectionCandidate};
pub use matcher::DictionaryMatcher;
