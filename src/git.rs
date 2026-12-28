use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    process::{Command, Output},
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GitState {
    pub available: bool,
    pub dirty: Option<bool>,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    pub tracked_candidate: Option<bool>,
    pub details: Vec<String>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}
fn git(root: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new("git")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
            "-C",
        ])
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .output()
}
fn text(root: &Path, args: &[&str]) -> Option<String> {
    git(root, args)
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
pub fn inspect(root: &Path) -> GitState {
    let mut state = GitState::default();
    let status = git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    );
    let out = match status {
        Ok(o) if o.status.success() => o,
        _ => {
            let repository = root.ancestors().any(|p| p.join(".git").exists());
            if repository {
                state
                    .blockers
                    .push("Repository exists but Git status cannot be verified".into());
            } else {
                state
                    .warnings
                    .push("No Git repository detected; Git protection is unavailable".into());
            }
            return state;
        }
    };
    state.available = true;
    state.dirty = Some(!out.stdout.is_empty());
    state.details = out
        .stdout
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .take(100)
        .map(|s| crate::safe_text(&String::from_utf8_lossy(s)))
        .collect();
    if state.dirty == Some(true) {
        state
            .warnings
            .push("Git has local changes; review Git details before sleep".into());
    }
    state.branch = text(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).or_else(|| {
        text(root, &["rev-parse", "--short", "HEAD"]).map(|id| format!("detached {id}"))
    });
    let index = git(root, &["ls-files", "-z", "--", "node_modules"]);
    let head = git(
        root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "-z",
            "HEAD",
            "--",
            "node_modules",
        ],
    );
    match (index, head) {
        (Ok(i), Ok(h)) if i.status.success() && h.status.success() => {
            let tracked = !i.stdout.is_empty() || !h.stdout.is_empty();
            state.tracked_candidate = Some(tracked);
            if tracked {
                state
                    .blockers
                    .push("Candidate contains tracked or staged Git content".into());
            }
        }
        _ => {
            state.blockers.push("Candidate tracking identity cannot be established; commit or resolve Git state first".into());
        }
    }
    state.upstream = text(
        root,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
    );
    if state.upstream.is_some() {
        if let Some(counts) = text(
            root,
            &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
        ) {
            let parts: Vec<_> = counts.split_whitespace().collect();
            if parts.len() == 2 {
                state.ahead = parts[0].parse().ok();
                state.behind = parts[1].parse().ok();
            }
        }
    }
    if state.upstream.is_none() {
        state
            .warnings
            .push("No upstream is configured; unpushed commits are unknown".into());
    } else if state.ahead.unwrap_or(0) > 0 {
        state.warnings.push(format!(
            "{} unpushed commits relative to local tracking refs; no network fetch was performed",
            state.ahead.unwrap_or(0)
        ));
    }
    state
}
