use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use pulldown_cmark::{Options, Parser};
use serde::{Deserialize, Serialize};

use crate::adk;
use crate::structured::{list_graph_deltas, list_summaries, KeyConceptArtifact, SummaryArtifact};
use crate::workspace::ensure_workspace;
use tracing::{info, warn};

#[derive(Debug, Serialize, Deserialize)]
pub struct DeliverableArtifact {
    pub source_folder: String,
    pub path: String,
    pub generated_at: String,
    pub generated_at_human: String,
    pub title: String,
    pub markdown: String,
    pub html: String,
    #[serde(default)]
    pub adk_used: bool,
    #[serde(default)]
    pub adk_log_path: Option<String>,
}

pub fn generate_deliverable(root: &Path, folder: &str) -> std::io::Result<DeliverableArtifact> {
    let descriptor = ensure_workspace(root)?;

    let summary = find_summary_for(root, folder)?;
    let graph = find_graph_for(root, folder)?;
    let raw_notes = PathBuf::from(&descriptor.raw_dir)
        .join(folder)
        .join("notes.md");

    let mut adk_used = false;
    let mut adk_log_path: Option<String> = None;
    let contents = match adk::generate_markdown(&raw_notes) {
        Ok(call) => {
            let adk::AdkCall { output, log_path } = call;
            if let Some(markdown) = output {
                adk_used = true;
                adk_log_path = log_path;
                info!(folder = %folder, "ADK deliverable generated");
                markdown
            } else {
                synthesize_markdown(folder, summary.as_ref(), graph.as_ref())
            }
        }
        Err(error) => {
            warn!(?error, folder = %folder, "Falling back to heuristic markdown synthesis");
            synthesize_markdown(folder, summary.as_ref(), graph.as_ref())
        }
    };

    let (generated_at, generated_human) = current_timestamps();
    let deliverable_path = PathBuf::from(&descriptor.final_dir).join(format!("{}.md", folder));
    fs::create_dir_all(deliverable_path.parent().unwrap())?;

    let html = markdown_to_html(&contents);

    let artifact = DeliverableArtifact {
        source_folder: folder.to_string(),
        path: deliverable_path.display().to_string(),
        generated_at,
        generated_at_human: generated_human,
        title: derive_title(folder, summary.as_ref()),
        markdown: contents.clone(),
        html,
        adk_used,
        adk_log_path,
    };

    let mut file = File::create(&deliverable_path)?;
    file.write_all(contents.as_bytes())?;
    persist_metadata(&deliverable_path, &artifact)?;

    Ok(artifact)
}

pub fn list_deliverables(root: &Path) -> std::io::Result<Vec<DeliverableArtifact>> {
    let descriptor = ensure_workspace(root)?;
    let final_dir = PathBuf::from(&descriptor.final_dir);
    let mut artifacts = Vec::new();

    if !final_dir.exists() {
        return Ok(artifacts);
    }

    for entry in fs::read_dir(&final_dir)? {
        let entry = entry?;
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }

        let markdown = fs::read_to_string(entry.path())?;
        let source_folder = entry
            .path()
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_string();
        let html = markdown_to_html(&markdown);
        let metadata_path = entry.path().with_extension("json");
        let (generated_at, generated_at_human, adk_used, adk_log_path) = if metadata_path.exists() {
            let data = fs::read_to_string(&metadata_path)?;
            serde_json::from_str::<DeliverableMetadata>(&data)
                .map(|meta| {
                    let human = meta
                        .generated_at_human
                        .or_else(|| parse_rfc3339_to_human(&meta.generated_at))
                        .unwrap_or_else(|| meta.generated_at.clone());
                    (
                        meta.generated_at,
                        human,
                        meta.adk_used.unwrap_or(false),
                        meta.adk_log_path,
                    )
                })
                .unwrap_or_else(|_| {
                    let (ts, human) = current_timestamps();
                    (ts, human, false, None)
                })
        } else {
            let (ts, human) = current_timestamps();
            (ts, human, false, None)
        };

        artifacts.push(DeliverableArtifact {
            source_folder,
            path: entry.path().display().to_string(),
            generated_at,
            generated_at_human,
            title: derive_title_from_markdown(&markdown),
            markdown,
            html,
            adk_used,
            adk_log_path,
        });
    }

    artifacts.sort_by(|a, b| b.generated_at.cmp(&a.generated_at));
    Ok(artifacts)
}

pub fn render_markdown(markdown: &str) -> String {
    markdown_to_html(markdown)
}

fn find_summary_for(root: &Path, folder: &str) -> std::io::Result<Option<SummaryArtifact>> {
    let summaries = list_summaries(root)?;
    Ok(summaries
        .into_iter()
        .find(|item| item.source_folder == folder))
}

fn find_graph_for(root: &Path, folder: &str) -> std::io::Result<Option<KeyConceptArtifact>> {
    let graphs = list_graph_deltas(root)?;
    Ok(graphs.into_iter().find(|item| item.source_folder == folder))
}

fn synthesize_markdown(
    folder: &str,
    summary: Option<&SummaryArtifact>,
    graph: Option<&KeyConceptArtifact>,
) -> String {
    let mut lines = Vec::new();

    lines.push(format!("# Deliverable for {folder}"));
    lines.push(String::new());

    if let Some(summary) = summary {
        lines.push("## Executive Summary".to_string());
        lines.push(summary.summary.executive.clone());
        lines.push(String::new());

        if !summary.summary.detailed.is_empty() {
            lines.push("## Key Details".to_string());
            for point in &summary.summary.detailed {
                lines.push(format!("- {point}"));
            }
            lines.push(String::new());
        }

        if !summary.summary.action_items.is_empty() {
            lines.push("## Action Items".to_string());
            for item in &summary.summary.action_items {
                lines.push(format!("- [ ] {item}"));
            }
            lines.push(String::new());
        }
    } else {
        lines.push("## Executive Summary".to_string());
        lines.push("Summary pending upstream generation.".to_string());
        lines.push(String::new());
    }

    if let Some(graph) = graph {
        if !graph.entities.is_empty() {
            lines.push("## Entities".to_string());
            for entity in &graph.entities {
                lines.push(format!(
                    "- **{}** ({}) confidence {:.2}",
                    entity.name, entity.kind, entity.confidence
                ));
            }
            lines.push(String::new());
        }

        if !graph.relationships.is_empty() {
            lines.push("## Relationships".to_string());
            for relationship in &graph.relationships {
                lines.push(format!(
                    "- **{}** → **{}** — {}",
                    relationship.from, relationship.to, relationship.description
                ));
            }
            lines.push(String::new());
        }

        if !graph.tags.is_empty() {
            lines.push("## Tags".to_string());
            lines.push(
                graph
                    .tags
                    .iter()
                    .map(|tag| format!("`#{tag}`"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            lines.push(String::new());
        }
    }

    lines.push("---".to_string());
    lines.push("_Generated by Universal AI Workspace templates._".to_string());

    lines.join("\n")
}

fn markdown_to_html(markdown: &str) -> String {
    let parser = Parser::new_ext(markdown, Options::all());
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    html
}

fn derive_title(folder: &str, summary: Option<&SummaryArtifact>) -> String {
    if let Some(summary) = summary {
        let first_line = summary.summary.executive.lines().next().unwrap_or(folder);
        if !first_line.trim().is_empty() {
            return first_line.trim().to_string();
        }
    }
    format!("Deliverable - {folder}")
}

fn derive_title_from_markdown(markdown: &str) -> String {
    for line in markdown.lines() {
        if line.starts_with('#') {
            return line.trim_matches('#').trim().to_string();
        }
    }
    "Deliverable".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
struct DeliverableMetadata {
    generated_at: String,
    #[serde(default)]
    generated_at_human: Option<String>,
    #[serde(default)]
    adk_used: Option<bool>,
    #[serde(default)]
    adk_log_path: Option<String>,
}

fn persist_metadata(path: &Path, artifact: &DeliverableArtifact) -> std::io::Result<()> {
    let metadata = DeliverableMetadata {
        generated_at: artifact.generated_at.clone(),
        generated_at_human: Some(artifact.generated_at_human.clone()),
        adk_used: Some(artifact.adk_used),
        adk_log_path: artifact.adk_log_path.clone(),
    };
    let metadata_path = path.with_extension("json");
    let mut file = File::create(metadata_path)?;
    file.write_all(serde_json::to_string_pretty(&metadata)?.as_bytes())?;
    Ok(())
}

fn current_timestamps() -> (String, String) {
    let now = Utc::now();
    (now.to_rfc3339(), format_date(now))
}

fn format_date(date: DateTime<Utc>) -> String {
    date.with_timezone(&Local)
        .format("%b %d, %Y %H:%M")
        .to_string()
}

fn parse_rfc3339_to_human(timestamp: &str) -> Option<String> {
    DateTime::parse_from_rfc3339(timestamp).ok().map(|dt| {
        dt.with_timezone(&Local)
            .format("%b %d, %Y %H:%M")
            .to_string()
    })
}
