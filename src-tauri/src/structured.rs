use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::{adk, workspace::ensure_workspace};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryLayers {
    pub executive: String,
    pub detailed: Vec<String>,
    pub action_items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryArtifact {
    pub source_folder: String,
    pub path: String,
    pub generated_at: String,
    pub summary: SummaryLayers,
    #[serde(default)]
    pub adk_used: bool,
    #[serde(default)]
    pub adk_log_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyConceptEntity {
    pub name: String,
    pub kind: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyConceptRelationship {
    pub from: String,
    pub to: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyConceptArtifact {
    pub source_folder: String,
    pub path: String,
    pub generated_at: String,
    pub entities: Vec<KeyConceptEntity>,
    pub relationships: Vec<KeyConceptRelationship>,
    pub tags: Vec<String>,
    #[serde(default)]
    pub adk_used: bool,
    #[serde(default)]
    pub adk_log_path: Option<String>,
}

pub fn summarize_entry(root: &Path, folder: &str) -> std::io::Result<SummaryArtifact> {
    let descriptor = ensure_workspace(root)?;
    let raw_folder = PathBuf::from(&descriptor.raw_dir).join(folder);
    let notes_path = raw_folder.join("notes.md");
    let contents = fs::read_to_string(&notes_path)?;
    let (summary, adk_used, adk_log_path) = match try_adk_summary(&notes_path) {
        Ok(Some((summary, log_path))) => {
            info!(folder = %folder, "ADK summary generated");
            (summary, true, log_path)
        }
        Ok(None) => (build_layers(&contents), false, None),
        Err(error) => {
            warn!(?error, folder = %folder, "Falling back to heuristic summary generation");
            (build_layers(&contents), false, None)
        }
    };

    let generated_at = Utc::now().to_rfc3339();
    let summary_path = PathBuf::from(&descriptor.summaries_dir).join(format!("{}.json", folder));
    fs::create_dir_all(summary_path.parent().unwrap())?;

    let artifact = SummaryArtifact {
        source_folder: folder.to_string(),
        path: summary_path.display().to_string(),
        generated_at,
        summary,
        adk_used,
        adk_log_path,
    };

    let mut file = File::create(&summary_path)?;
    file.write_all(serde_json::to_string_pretty(&artifact)?.as_bytes())?;

    Ok(artifact)
}

pub fn list_summaries(root: &Path) -> std::io::Result<Vec<SummaryArtifact>> {
    let descriptor = ensure_workspace(root)?;
    let mut artifacts = Vec::new();
    let summaries_dir = PathBuf::from(&descriptor.summaries_dir);

    if !summaries_dir.exists() {
        return Ok(artifacts);
    }

    for entry in fs::read_dir(summaries_dir)? {
        let entry = entry?;
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let data = fs::read_to_string(entry.path())?;
        if let Ok(artifact) = serde_json::from_str::<SummaryArtifact>(&data) {
            artifacts.push(artifact);
        }
    }

    artifacts.sort_by(|a, b| b.generated_at.cmp(&a.generated_at));
    Ok(artifacts)
}

pub fn extract_key_concepts(root: &Path, folder: &str) -> std::io::Result<KeyConceptArtifact> {
    let descriptor = ensure_workspace(root)?;
    let raw_folder = PathBuf::from(&descriptor.raw_dir).join(folder);
    let notes_path = raw_folder.join("notes.md");
    let contents = fs::read_to_string(&notes_path)?;
    let mut adk_used = false;
    let mut adk_log_path: Option<String> = None;
    let (entities, relationships, tags) = match try_adk_key_concepts(&notes_path) {
        Ok(Some((entities, relationships, tags, log_path))) => {
            info!(folder = %folder, "ADK key concepts extracted");
            adk_used = true;
            adk_log_path = log_path;
            (entities, relationships, tags)
        }
        Ok(None) => build_graph_data(&contents),
        Err(error) => {
            warn!(?error, folder = %folder, "Falling back to heuristic key concept extraction");
            build_graph_data(&contents)
        }
    };

    let generated_at = Utc::now().to_rfc3339();
    let graph_path = PathBuf::from(&descriptor.graph_dir).join(format!("{}.json", folder));
    fs::create_dir_all(graph_path.parent().unwrap())?;

    let artifact = KeyConceptArtifact {
        source_folder: folder.to_string(),
        path: graph_path.display().to_string(),
        generated_at,
        entities,
        relationships,
        tags,
        adk_used,
        adk_log_path,
    };

    let mut file = File::create(&graph_path)?;
    file.write_all(serde_json::to_string_pretty(&artifact)?.as_bytes())?;

    Ok(artifact)
}

pub fn list_graph_deltas(root: &Path) -> std::io::Result<Vec<KeyConceptArtifact>> {
    let descriptor = ensure_workspace(root)?;
    let mut artifacts = Vec::new();
    let graph_dir = PathBuf::from(&descriptor.graph_dir);

    if !graph_dir.exists() {
        return Ok(artifacts);
    }

    for entry in fs::read_dir(graph_dir)? {
        let entry = entry?;
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let data = fs::read_to_string(entry.path())?;
        if let Ok(artifact) = serde_json::from_str::<KeyConceptArtifact>(&data) {
            artifacts.push(artifact);
        }
    }

    artifacts.sort_by(|a, b| b.generated_at.cmp(&a.generated_at));
    Ok(artifacts)
}

fn build_layers(contents: &str) -> SummaryLayers {
    let lines: Vec<&str> = contents
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();

    if lines.is_empty() {
        return SummaryLayers {
            executive: "No content provided.".to_string(),
            detailed: vec![],
            action_items: vec![],
        };
    }

    let executive = lines.first().unwrap_or(&"No content provided.").to_string();

    let detailed = lines.iter().take(5).map(|line| line.to_string()).collect();

    let action_items = contents
        .lines()
        .filter_map(|line| extract_action_item(line))
        .collect();

    SummaryLayers {
        executive,
        detailed,
        action_items,
    }
}

fn extract_action_item(line: &str) -> Option<String> {
    let normalized = line.trim();
    if normalized.starts_with("- [") {
        Some(normalized.to_string())
    } else if normalized.to_ascii_lowercase().starts_with("action:") {
        Some(normalized.to_string())
    } else if normalized.to_ascii_lowercase().contains("todo") {
        Some(normalized.to_string())
    } else {
        None
    }
}

fn build_graph_data(
    contents: &str,
) -> (
    Vec<KeyConceptEntity>,
    Vec<KeyConceptRelationship>,
    Vec<String>,
) {
    let mut entities = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let mut relationships = Vec::new();

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim();
            if !heading.is_empty() {
                entities.insert(heading.to_string());
            }
        }

        for token in trimmed.split_whitespace() {
            if let Some(tag) = token.strip_prefix('#') {
                if !tag.is_empty() {
                    tags.insert(
                        tag.trim_matches(|c: char| !c.is_alphanumeric())
                            .to_ascii_lowercase(),
                    );
                }
            }
        }

        if let Some((subject, rest)) = trimmed.split_once(':') {
            let subject = subject.trim();
            let rest = rest.trim();
            if !subject.is_empty() && !rest.is_empty() {
                entities.insert(subject.to_string());
                relationships.push(KeyConceptRelationship {
                    from: subject.to_string(),
                    to: rest.to_string(),
                    description: "Descriptive link".to_string(),
                });
            }
        }
    }

    let mut capitalised = HashSet::new();
    for token in contents.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| !c.is_alphanumeric());
        if cleaned.len() > 3
            && cleaned
                .chars()
                .next()
                .map(|ch| ch.is_uppercase())
                .unwrap_or(false)
        {
            capitalised.insert(cleaned.to_string());
        }
    }

    for item in capitalised {
        entities.insert(item);
    }

    let entities_vec = entities
        .into_iter()
        .take(25)
        .map(|name| KeyConceptEntity {
            name,
            kind: "concept".to_string(),
            confidence: 0.6,
        })
        .collect();

    let tags_vec = tags.into_iter().take(25).collect();

    (entities_vec, relationships, tags_vec)
}

fn try_adk_summary(
    notes_path: &Path,
) -> Result<Option<(SummaryLayers, Option<String>)>, adk::AdkError> {
    let adk::AdkCall { output, log_path } = adk::summarize_notes(notes_path)?;
    if let Some(value) = output {
        let layers: SummaryLayers = serde_json::from_value(value).map_err(adk::AdkError::Json)?;
        Ok(Some((layers, log_path)))
    } else {
        Ok(None)
    }
}

fn try_adk_key_concepts(
    notes_path: &Path,
) -> Result<
    Option<(
        Vec<KeyConceptEntity>,
        Vec<KeyConceptRelationship>,
        Vec<String>,
        Option<String>,
    )>,
    adk::AdkError,
> {
    let adk::AdkCall { output, log_path } = adk::extract_key_concepts(notes_path)?;
    if let Some(value) = output {
        #[derive(Deserialize)]
        struct Concepts {
            entities: Vec<KeyConceptEntity>,
            relationships: Vec<KeyConceptRelationship>,
            tags: Vec<String>,
        }

        let concepts: Concepts = serde_json::from_value(value).map_err(adk::AdkError::Json)?;
        Ok(Some((
            concepts.entities,
            concepts.relationships,
            concepts.tags,
            log_path,
        )))
    } else {
        Ok(None)
    }
}
