use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const SETTINGS_FILENAME: &str = "settings.json";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub last_workspace_root: Option<String>,
}

pub fn load(app_dir: &Path) -> std::io::Result<AppSettings> {
    let path = settings_path(app_dir);
    if !path.exists() {
        return Ok(AppSettings::default());
    }

    let bytes = fs::read(path)?;
    let settings = serde_json::from_slice(&bytes).unwrap_or_default();
    Ok(settings)
}

pub fn save(app_dir: &Path, settings: &AppSettings) -> std::io::Result<()> {
    let path = settings_path(app_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let payload = serde_json::to_vec_pretty(settings)?;
    fs::write(path, payload)
}

fn settings_path(app_dir: &Path) -> PathBuf {
    app_dir.join(SETTINGS_FILENAME)
}
