// Tauri commands module

pub mod dictionary;
pub mod llm;
#[cfg(feature = "local-asr")]
pub mod model;
pub mod performance;
pub mod transcribe;
