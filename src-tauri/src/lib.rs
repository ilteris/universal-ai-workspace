pub mod adk;
pub mod agents;
pub mod generator;
pub mod ingestion;
pub mod settings;
pub mod structured;
pub mod workspace;

use std::path::PathBuf;

use tauri::Manager;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
fn get_default_workflow() -> agents::WorkflowSpec {
    agents::DEFAULT_WORKFLOW.clone()
}

#[tauri::command]
fn ensure_workspace(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<workspace::WorkspaceDescriptor, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;
    let descriptor =
        workspace::ensure_workspace(&resolved_root).map_err(|error| error.to_string())?;

    persist_last_workspace_root(&app_handle, base_dir)?;

    Ok(descriptor)
}

#[tauri::command]
fn ingest_raw_notes(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
    title: Option<String>,
    content: String,
) -> Result<ingestion::IngestionResult, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;

    ingestion::ingest_markdown(&resolved_root, title.as_deref(), &content)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn list_raw_entries(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<Vec<ingestion::RawEntry>, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;

    ingestion::list_raw_entries(&resolved_root).map_err(|error| error.to_string())
}

#[tauri::command]
async fn summarize_entry(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
    folder: String,
) -> Result<structured::SummaryArtifact, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;
    let handle = tauri::async_runtime::spawn_blocking(move || {
        structured::summarize_entry(&resolved_root, &folder)
    });

    handle
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn list_summaries(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<Vec<structured::SummaryArtifact>, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;

    structured::list_summaries(&resolved_root).map_err(|error| error.to_string())
}

#[tauri::command]
async fn extract_key_concepts(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
    folder: String,
) -> Result<structured::KeyConceptArtifact, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;
    let handle = tauri::async_runtime::spawn_blocking(move || {
        structured::extract_key_concepts(&resolved_root, &folder)
    });

    handle
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn list_graph_deltas(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<Vec<structured::KeyConceptArtifact>, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;

    structured::list_graph_deltas(&resolved_root).map_err(|error| error.to_string())
}

#[tauri::command]
async fn generate_deliverable(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
    folder: String,
) -> Result<generator::DeliverableArtifact, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;
    let handle = tauri::async_runtime::spawn_blocking(move || {
        generator::generate_deliverable(&resolved_root, &folder)
    });

    handle
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn list_deliverables(
    app_handle: tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<Vec<generator::DeliverableArtifact>, String> {
    let resolved_root = resolve_root(&app_handle, base_dir.clone())?;

    generator::list_deliverables(&resolved_root).map_err(|error| error.to_string())
}

#[tauri::command]
fn render_markdown_preview(markdown: String) -> String {
    generator::render_markdown(&markdown)
}

#[tauri::command]
fn read_file_contents(path: String) -> Result<String, String> {
    if path.trim().is_empty() {
        return Err("Path cannot be empty".to_string());
    }

    std::fs::read_to_string(&path).map_err(|error| error.to_string())
}

#[tauri::command]
fn load_settings(app_handle: tauri::AppHandle) -> Result<settings::AppSettings, String> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to resolve application data directory: {}", error))?;

    settings::load(&app_dir).map_err(|error| error.to_string())
}

#[tauri::command]
fn save_settings(
    app_handle: tauri::AppHandle,
    settings: settings::AppSettings,
) -> Result<settings::AppSettings, String> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to resolve application data directory: {}", error))?;

    settings::save(&app_dir, &settings).map_err(|error| error.to_string())?;

    settings::load(&app_dir).map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            get_default_workflow,
            ensure_workspace,
            ingest_raw_notes,
            list_raw_entries,
            summarize_entry,
            list_summaries,
            extract_key_concepts,
            list_graph_deltas,
            generate_deliverable,
            list_deliverables,
            render_markdown_preview,
            read_file_contents,
            load_settings,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn resolve_root(
    app_handle: &tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<PathBuf, String> {
    match base_dir {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => app_handle
            .path()
            .app_data_dir()
            .map_err(|error| format!("Unable to resolve application data directory: {}", error)),
    }
}

fn persist_last_workspace_root(
    app_handle: &tauri::AppHandle,
    base_dir: Option<String>,
) -> Result<(), String> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to resolve application data directory: {}", error))?;

    let mut settings = settings::load(&app_dir).map_err(|error| error.to_string())?;
    settings.last_workspace_root = base_dir;

    settings::save(&app_dir, &settings).map_err(|error| error.to_string())
}
