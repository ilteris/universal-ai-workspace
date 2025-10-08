use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::workspace::ensure_workspace;

#[derive(Debug, Serialize)]
pub struct IngestionResult {
    pub folder: String,
    pub notes_path: String,
    pub created_at: String,
    pub created_at_human: String,
    pub bytes_written: usize,
}

#[derive(Debug, Serialize)]
pub struct RawEntry {
    pub folder: String,
    pub notes_path: String,
    pub created_at: String,
    pub created_at_human: String,
    pub modified_at: String,
    pub modified_at_human: String,
    pub size: u64,
}

pub fn ingest_markdown(
    root: &Path,
    title: Option<&str>,
    content: &str,
) -> std::io::Result<IngestionResult> {
    let descriptor = ensure_workspace(root)?;
    let now = Utc::now();
    let slug = title
        .and_then(|raw| slug::slugify(raw))
        .filter(|candidate| !candidate.is_empty())
        .unwrap_or_else(|| "entry".to_string());
    let folder_name = format!("{}-{}", now.format("%Y%m%dT%H%M%SZ"), slug);

    let folder_path = PathBuf::from(&descriptor.raw_dir).join(&folder_name);
    fs::create_dir_all(&folder_path)?;
    let notes_path = folder_path.join("notes.md");

    let mut file = fs::File::create(&notes_path)?;
    file.write_all(content.as_bytes())?;

    Ok(IngestionResult {
        folder: folder_name,
        notes_path: notes_path.display().to_string(),
        created_at: now.to_rfc3339(),
        created_at_human: format_date(now),
        bytes_written: content.len(),
    })
}

pub fn list_raw_entries(root: &Path) -> std::io::Result<Vec<RawEntry>> {
    let descriptor = ensure_workspace(root)?;
    let mut entries = Vec::new();

    for entry in fs::read_dir(PathBuf::from(&descriptor.raw_dir))? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let notes_path = path.join("notes.md");
        if !notes_path.exists() {
            continue;
        }

        let metadata = fs::metadata(&notes_path)?;
        let created_at = metadata
            .created()
            .or_else(|_| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let modified_at = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);

        entries.push(RawEntry {
            folder: entry.file_name().to_string_lossy().to_string(),
            notes_path: notes_path.display().to_string(),
            created_at: format_system_time(created_at),
            created_at_human: format_system_time_human(created_at),
            modified_at: format_system_time(modified_at),
            modified_at_human: format_system_time_human(modified_at),
            size: metadata.len(),
        });
    }

    // newest first based on folder name lexicographically (ISO timestamp prefix)
    entries.sort_by(|a, b| b.folder.cmp(&a.folder));

    Ok(entries)
}

fn format_system_time(time: SystemTime) -> String {
    DateTime::<Utc>::from(time).to_rfc3339()
}

fn format_system_time_human(time: SystemTime) -> String {
    format_date(DateTime::<Utc>::from(time))
}

fn format_date(date: DateTime<Utc>) -> String {
    date.with_timezone(&chrono::Local)
        .format("%b %d, %Y %H:%M")
        .to_string()
}

mod slug {
    pub fn slugify(input: &str) -> Option<String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }

        let mut slug = String::with_capacity(trimmed.len());
        let mut prev_dash = false;

        for ch in trimmed.chars() {
            match ch {
                'a'..='z' | '0'..='9' => {
                    slug.push(ch);
                    prev_dash = false;
                }
                'A'..='Z' => {
                    slug.push(ch.to_ascii_lowercase());
                    prev_dash = false;
                }
                ' ' | '\n' | '\r' | '\t' | '-' | '_' => {
                    if !prev_dash {
                        slug.push('-');
                        prev_dash = true;
                    }
                }
                _ => {
                    if !prev_dash {
                        slug.push('-');
                        prev_dash = true;
                    }
                }
            }
        }

        let slug = slug.trim_matches('-').to_owned();
        if slug.is_empty() {
            None
        } else {
            Some(slug)
        }
    }
}
