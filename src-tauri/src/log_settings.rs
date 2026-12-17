use crate::paths::logs_dir;
use crate::paths::models_dir;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

/// 从前端接收日志消息
#[tauri::command]
pub fn log_from_frontend(level: String, message: String) -> Result<(), String> {
    match level.as_str() {
        "trace" => log::trace!("{}", message),
        "debug" => log::debug!("{}", message),
        "info" => log::info!("{}", message),
        "warn" => log::warn!("{}", message),
        "error" => log::error!("{}", message),
        _ => log::info!("[{}] {}", level, message),
    }
    Ok(())
}

/// 日志级别枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace = 1,
    Debug = 2,
    Info = 3,
    Warn = 4,
    Error = 5,
}

impl Default for LogLevel {
    fn default() -> Self {
        LogLevel::Warn
    }
}

impl LogLevel {
    /// 从字符串解析日志级别
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "trace" => Some(LogLevel::Trace),
            "debug" => Some(LogLevel::Debug),
            "info" => Some(LogLevel::Info),
            "warn" => Some(LogLevel::Warn),
            "error" => Some(LogLevel::Error),
            _ => None,
        }
    }

    /// 转换为 log::LevelFilter
    pub fn to_level_filter(self) -> log::LevelFilter {
        match self {
            LogLevel::Trace => log::LevelFilter::Trace,
            LogLevel::Debug => log::LevelFilter::Debug,
            LogLevel::Info => log::LevelFilter::Info,
            LogLevel::Warn => log::LevelFilter::Warn,
            LogLevel::Error => log::LevelFilter::Error,
        }
    }
}

/// 从 u8 转换为 log::LevelFilter
pub fn level_filter_from_u8(level: u8) -> log::LevelFilter {
    log::LevelFilter::iter()
        .find(|f| *f as u8 == level)
        .unwrap_or(log::LevelFilter::Warn)
}

// Preserve short, payload-free provider timing records at the application's
// default Warn setting without enabling unrelated verbose logs.
pub fn file_enabled(metadata: &log::Metadata<'_>, level: log::LevelFilter) -> bool {
    metadata.level() <= level
        || (level == log::LevelFilter::Warn
            && matches!(metadata.target(), "voconly::codex_metrics" | "voconly::uai_metrics" | "voconly::mic_metrics" | "voconly::edit_metrics" | "voconly::asr_metrics")
            && metadata.level() == log::Level::Info)
}

/// 全局原子变量存储文件日志级别
pub static FILE_LOG_LEVEL: AtomicU8 = AtomicU8::new(log::LevelFilter::Info as u8);

/// 获取当前日志目录路径
#[tauri::command]
pub fn get_log_dir_path() -> Result<String, String> {
    let log_dir = logs_dir()?;
    Ok(log_dir.to_string_lossy().to_string())
}

/// 在文件管理器中打开日志目录
#[tauri::command]
pub fn open_log_dir() -> Result<(), String> {
    let log_dir = logs_dir()?;

    // 在文件管理器中打开
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&log_dir)
            .spawn()
            .map_err(|e| format!("Failed to open log directory: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&log_dir)
            .spawn()
            .map_err(|e| format!("Failed to open log directory: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&log_dir)
            .spawn()
            .map_err(|e| format!("Failed to open log directory: {}", e))?;
    }

    Ok(())
}

/// 获取模型目录路径
#[tauri::command]
pub fn get_models_dir_path() -> Result<String, String> {
    let models_dir_path = models_dir()?;
    Ok(models_dir_path.to_string_lossy().to_string())
}

/// 在文件管理器中打开模型目录
#[tauri::command]
pub fn open_models_dir() -> Result<(), String> {
    let models_dir_path = models_dir()?;

    // 在文件管理器中打开
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&models_dir_path)
            .spawn()
            .map_err(|e| format!("Failed to open models directory: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&models_dir_path)
            .spawn()
            .map_err(|e| format!("Failed to open models directory: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&models_dir_path)
            .spawn()
            .map_err(|e| format!("Failed to open models directory: {}", e))?;
    }

    Ok(())
}

/// 获取当前日志级别
#[tauri::command]
pub fn get_log_level() -> String {
    let level = FILE_LOG_LEVEL.load(Ordering::Relaxed);
    level_filter_from_u8(level).to_string().to_ascii_lowercase()
}

#[tauri::command]
pub fn set_log_level(
    level: String,
    services: tauri::State<'_, crate::config::AppServices>,
) -> Result<(), String> {
    let log_level = LogLevel::from_str(&level).ok_or("Invalid log level")?;
    let mut config = services.config.lock().map_err(|e| e.to_string())?.clone();
    config.log_level = Some(level.to_ascii_lowercase());
    crate::config::save_config_internal(&config, &services)?;
    FILE_LOG_LEVEL.store(log_level.to_level_filter() as u8, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_filter_roundtrips_and_only_keeps_sanitized_metrics_at_warn() {
        for level in log::LevelFilter::iter() {
            assert_eq!(level_filter_from_u8(level as u8), level);
        }
        let info = log::Metadata::builder()
            .level(log::Level::Info)
            .target("app")
            .build();
        let metrics = log::Metadata::builder()
            .level(log::Level::Info)
            .target("voconly::codex_metrics")
            .build();
        let asr = log::Metadata::builder().level(log::Level::Info).target("voconly::asr_metrics").build();
        assert!(file_enabled(&asr, log::LevelFilter::Warn));
        assert!(!file_enabled(&asr, log::LevelFilter::Error));
        assert!(!file_enabled(&info, log::LevelFilter::Warn));
        assert!(file_enabled(&metrics, log::LevelFilter::Warn));
        assert!(file_enabled(&info, log::LevelFilter::Debug));
        assert!(!file_enabled(&metrics, log::LevelFilter::Error));
    }
}
