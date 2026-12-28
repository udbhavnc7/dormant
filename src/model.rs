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
    pub git: crate::git::GitState,
    pub items: Vec<InventoryItem>,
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
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InventoryItem {
    pub path: String,
    pub classification: String,
    pub logical_bytes: Option<u64>,
    pub allocated_bytes: Option<u64>,
    pub reason: String,
    pub evidence: Vec<String>,
    pub remediation: Option<String>,
}

pub fn safe_text(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    for code in chars.by_ref() {
                        if ('@'..='~').contains(&code) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(code) = chars.next() {
                        if code == '\u{7}' {
                            break;
                        }
                        if code == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out
}
