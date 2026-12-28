use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub root: PathBuf,
    pub identity: String,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scan {
    pub schema: u8,
    pub project: Project,
    pub logical_bytes: Option<u64>,
    pub tree_digest: Option<String>,
    pub manifest_digest: Option<String>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub protected: Vec<String>,
    pub freed_bytes: u64,
}

pub fn safe_text(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || c == '\u{1b}' {
                '�'
            } else {
                c
            }
        })
        .collect()
}
