use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum AdkError {
    #[error("ADK runner not configured (set ADK_RUNNER_PATH)")]
    RunnerNotConfigured,
    #[error("Failed to spawn ADK runner: {0}")]
    Spawn(std::io::Error),
    #[error("ADK runner exited with status {status}: {stderr}")]
    NonZero { status: i32, stderr: String },
    #[error("Failed to parse ADK output: {0}")]
    Json(serde_json::Error),
}

#[derive(Debug, Deserialize)]
pub struct AdkResponse<T> {
    pub data: Option<T>,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct AdkCall<T> {
    pub output: Option<T>,
    pub log_path: Option<String>,
}

pub fn summarize_notes(notes_path: &Path) -> Result<AdkCall<serde_json::Value>, AdkError> {
    run_agent::<serde_json::Value>("summarizer", notes_path)
}

pub fn extract_key_concepts(notes_path: &Path) -> Result<AdkCall<serde_json::Value>, AdkError> {
    run_agent::<serde_json::Value>("key_concepts", notes_path)
}

pub fn generate_markdown(notes_path: &Path) -> Result<AdkCall<String>, AdkError> {
    run_agent::<serde_json::Value>("generator", notes_path).and_then(|call| {
        if let Some(value) = call.output {
            match value {
                serde_json::Value::String(markdown) => Ok(AdkCall {
                    output: Some(markdown),
                    log_path: call.log_path,
                }),
                other => Ok(AdkCall {
                    output: Some(other.to_string()),
                    log_path: call.log_path,
                }),
            }
        } else {
            Ok(AdkCall {
                output: None,
                log_path: call.log_path,
            })
        }
    })
}

fn run_agent<T: for<'de> serde::Deserialize<'de> + serde::Serialize>(
    agent: &str,
    notes_path: &Path,
) -> Result<AdkCall<T>, AdkError> {
    let runner_path =
        std::env::var("ADK_RUNNER_PATH").map_err(|_| AdkError::RunnerNotConfigured)?;
    let python = std::env::var("ADK_PYTHON").unwrap_or_else(|_| "python3".to_string());

    let output = Command::new(python)
        .arg(&runner_path)
        .arg(agent)
        .arg(notes_path)
        .envs(filtered_env())
        .output()
        .map_err(AdkError::Spawn)?;

    if !output.status.success() {
        return Err(AdkError::NonZero {
            status: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        });
    }

    if output.stdout.is_empty() {
        return Ok(AdkCall {
            output: None,
            log_path: None,
        });
    }

    let response: AdkResponse<T> =
        serde_json::from_slice(&output.stdout).map_err(AdkError::Json)?;
    if let Some(error) = response.error {
        tracing::warn!("adk.error" = %error, "ADK runner responded with error");
        Ok(AdkCall {
            output: None,
            log_path: None,
        })
    } else {
        let log_path = if let Some(ref value) = response.data {
            match log_to_disk(agent, notes_path, value) {
                Ok(path) => Some(path),
                Err(err) => {
                    tracing::warn!(?err, "Failed to record ADK output to disk");
                    None
                }
            }
        } else {
            None
        };

        Ok(AdkCall {
            output: response.data,
            log_path,
        })
    }
}

fn filtered_env() -> Vec<(String, String)> {
    let keys = [
        "GOOGLE_API_KEY",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GOOGLE_CLOUD_PROJECT",
        "GOOGLE_CLOUD_LOCATION",
    ];
    keys.iter()
        .filter_map(|key| std::env::var(key).ok().map(|v| ((*key).to_string(), v)))
        .collect()
}

fn log_to_disk<T: serde::Serialize>(
    agent: &str,
    notes_path: &Path,
    value: &T,
) -> std::io::Result<String> {
    let output_dir = notes_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("adk_output");
    fs::create_dir_all(&output_dir)?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let file_path = output_dir.join(format!("{}_{}.json", agent, timestamp));

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(file_path.clone())?;
    file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    Ok(file_path.to_string_lossy().to_string())
}
