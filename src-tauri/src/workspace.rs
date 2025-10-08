use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Canonical workspace layout rooted at a user-chosen directory.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceDescriptor {
    pub root: String,
    pub raw_dir: String,
    pub structured_dir: String,
    pub summaries_dir: String,
    pub graph_dir: String,
    pub final_dir: String,
}

impl WorkspaceDescriptor {
    fn from_paths(
        root: PathBuf,
        raw: PathBuf,
        structured: PathBuf,
        summaries: PathBuf,
        graph: PathBuf,
        final_dir: PathBuf,
    ) -> Self {
        WorkspaceDescriptor {
            root: root.display().to_string(),
            raw_dir: raw.display().to_string(),
            structured_dir: structured.display().to_string(),
            summaries_dir: summaries.display().to_string(),
            graph_dir: graph.display().to_string(),
            final_dir: final_dir.display().to_string(),
        }
    }
}

/// Ensures the directory layout used by the orchestrator exists and returns the descriptor.
pub fn ensure_workspace(root: &Path) -> std::io::Result<WorkspaceDescriptor> {
    let root = root.to_path_buf();
    let data_dir = root.join("data");
    let raw_dir = data_dir.join("raw");
    let structured_dir = data_dir.join("structured");
    let summaries_dir = structured_dir.join("summaries");
    let graph_dir = structured_dir.join("graph");
    let final_dir = data_dir.join("final");

    fs::create_dir_all(&raw_dir)?;
    fs::create_dir_all(&summaries_dir)?;
    fs::create_dir_all(&graph_dir)?;
    fs::create_dir_all(&final_dir)?;

    Ok(WorkspaceDescriptor::from_paths(
        root,
        raw_dir,
        structured_dir,
        summaries_dir,
        graph_dir,
        final_dir,
    ))
}
