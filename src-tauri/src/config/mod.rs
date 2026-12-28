pub mod secrets;

use crate::models::AppSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocalConfig {
    pub settings: AppSettings,
}

pub fn config_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("config.json")
}

pub fn load_config(app_data_dir: &Path) -> LocalConfig {
    let path = config_path(app_data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => LocalConfig::default(),
    }
}

pub fn save_config(app_data_dir: &Path, config: &LocalConfig) -> Result<(), String> {
    fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    let path = config_path(app_data_dir);
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn inbox_dir(app_data_dir: &Path, configured: Option<&str>) -> PathBuf {
    if let Some(path) = configured {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    app_data_dir.join("inbox")
}

pub fn ensure_inbox(app_data_dir: &Path, configured: Option<&str>) -> Result<PathBuf, String> {
    let dir = inbox_dir(app_data_dir, configured);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create inbox: {e}"))?;
    Ok(dir)
}
