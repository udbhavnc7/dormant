//! Plain-language guidance and explicitly disposable, offline practice data.
use anyhow::{Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn action_title(kind: &str) -> &str {
    match kind {
        "sleep" => "PUT DEPENDENCIES TO SLEEP",
        "wake" => "RESTORE DEPENDENCIES",
        "regenerate" => "DOWNLOAD AND RESTORE DEPENDENCIES",
        "rehearse" => "CHECK REINSTALL WORKS",
        "reclaim" => "FREE DISK SPACE",
        "recover" => "REPAIR INTERRUPTED OPERATION",
        _ => "REVIEW ACTION",
    }
}

pub fn action_explanation(kind: &str) -> &str {
    match kind {
        "sleep" => "Moves node_modules into private storage. Frees 0 B. Restore brings it back.",
        "wake" => {
            "Restores dependencies. Afterward, run your usual app command to verify it works."
        }
        "regenerate" => {
            "Downloads dependencies again because the saved copy was deleted. Needs matching Node/npm and internet. It will not overwrite an occupied folder."
        }
        "rehearse" => {
            "Downloads a clean reinstall and compares it with the snapshot. Needs Node/npm and network. Does not free space."
        }
        "reclaim" => {
            "Permanently deletes the saved dependencies. Requires a matching reinstall check. Later restore needs npm and network; future downloads can fail."
        }
        _ => "Inspect the evidence before continuing. Esc returns without confirming.",
    }
}

pub fn state_label(state: &str) -> &str {
    match state {
        "awake" => "Ready to work",
        "sleeping" => "Resting - saved copy available",
        "rehearsed" => "Reinstall checked - ready for space review",
        "regenerable" => "Saved copy removed - reinstall to restore",
        _ => "Needs attention - review recovery",
    }
}

pub fn next_step(state: &str) -> &str {
    match state {
        "awake" => "Press Enter to rest dependencies or open the space-saving guide.",
        "sleeping" => "Restore directly, or continue the space-saving guide.",
        "rehearsed" => "Review deletion to free space, or restore your saved copy.",
        "regenerable" => "Restore needs matching Node/npm and internet.",
        _ => "Open Repair interrupted operation. Conflicting files are kept.",
    }
}

pub fn completion_title(kind: &str) -> &str {
    match kind {
        "sleep" => "YOUR PROJECT IS RESTING",
        "wake" | "regenerate" => "READY TO WORK AGAIN",
        "rehearse" => "THE REINSTALL CHECK PASSED",
        "reclaim" => "THE SAVED COPY WAS REMOVED",
        "recover" => "RECOVERY REVIEW COMPLETED",
        _ => "STEP COMPLETED",
    }
}

pub fn completion_message(kind: &str) -> &str {
    match kind {
        "sleep" => {
            "node_modules is stored privately. Your code stayed in place. This step freed 0 B. Choose Restore dependencies to undo it."
        }
        "wake" | "regenerate" => {
            "node_modules is back in your project folder. Run your normal app command to check everything starts."
        }
        "rehearse" => {
            "A clean reinstall matched the saved dependencies. Your saved copy is still available. Space is freed only after a separate deletion review."
        }
        "reclaim" => {
            "The saved dependencies were deleted after verification. Your code stayed in place. Future restoration needs matching npm tools and internet; packages may become unavailable."
        }
        _ => "The verified outcome was recorded. Check your project's state before continuing.",
    }
}

pub fn friendly_issue(message: &str) -> (&'static str, &'static str) {
    let lower = message.to_lowercase();
    if lower.contains("occupied") {
        (
            "There is already a dependency folder here.",
            "Keep that folder. Review it before restoring; DORMANT will not replace your current files.",
        )
    } else if lower.contains("manifest") || lower.contains("lockfile") {
        (
            "The project's dependency files need attention.",
            "Choose a single-package npm folder containing package.json and package-lock.json. If they changed while resting, review those changes before restoring.",
        )
    } else if lower.contains("writer") || lower.contains("sharing") || lower.contains("lock") {
        (
            "Something may still be using this project.",
            "Stop its development server, package installer and other DORMANT jobs, then try again.",
        )
    } else if lower.contains("volume") || lower.contains("filesystem") || lower.contains("ntfs") {
        (
            "This storage location cannot perform this move.",
            "Use a supported local drive with DORMANT data on the same volume as the project. Network, cloud-linked and removable paths may be refused.",
        )
    } else if lower.contains("inspection only") || lower.contains("platform") {
        (
            "This platform is in inspection mode.",
            "You can inspect projects and change themes. File operations currently require supported Windows or Linux storage.",
        )
    } else if lower.contains("rehears") || lower.contains("receipt") || lower.contains("toolchain")
    {
        (
            "We need a matching reinstall check first.",
            "Choose Check reinstall works with matching Node/npm and internet. A failed check keeps your saved copy; do not delete it manually.",
        )
    } else if lower.contains("recovery") || lower.contains("evidence") {
        (
            "The last operation needs a careful review.",
            "Choose Repair interrupted operation. If the evidence conflicts, keep the files and inspect Activity before continuing.",
        )
    } else if lower.contains("network") || lower.contains("npm") || lower.contains("node") {
        (
            "The reinstall tools or connection need attention.",
            "Check Node.js, npm and internet access. Only public npm packages without install scripts are supported for exact reinstallation.",
        )
    } else {
        (
            "DORMANT stopped because a check did not pass.",
            "Read the details, resolve the reported issue and check the project again. Your files are not force-deleted to work around a failed check.",
        )
    }
}

pub fn history_text(history: &[serde_json::Value]) -> String {
    let mut text = String::from("RECENT ACTIVITY\n\n");
    if history.is_empty() {
        text.push_str("No operations yet. Adding or checking a project does not move files.\n");
    }
    for row in history.iter().take(30) {
        let field = |name: &str| row.get(name).and_then(|v| v.as_str()).unwrap_or("");
        text.push_str(&format!(
            "{}  {}\n  {}{}\n\n",
            field("time"),
            action_title(field("kind")),
            field("intent"),
            if field("result").is_empty() {
                String::new()
            } else {
                format!(" - {}", field("result"))
            }
        ));
    }
    text.push_str("Up/Down scroll | Enter returns");
    text
}

pub fn practice_root(state: &Path) -> Result<PathBuf> {
    let parent = state.parent().context("State directory has no parent")?;
    let root = parent.join(format!("dormant-practice-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join("node_modules/dormant-practice"))?;
    fs::write(
        root.join("package.json"),
        r#"{"name":"dormant-practice","version":"1.0.0","private":true,"dependencies":{"dormant-practice":"1.0.0"}}"#,
    )?;
    fs::write(
        root.join("package-lock.json"),
        r#"{"name":"dormant-practice","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"dormant-practice","version":"1.0.0","dependencies":{"dormant-practice":"1.0.0"}},"node_modules/dormant-practice":{"version":"1.0.0"}}}"#,
    )?;
    fs::write(
        root.join("node_modules/dormant-practice/index.js"),
        "module.exports = 'DORMANT practice works';\n",
    )?;
    fs::write(
        root.join("index.js"),
        "console.log(require('dormant-practice'));\n",
    )?;
    fs::write(root.join(".gitignore"), "node_modules/\n")?;
    fs::write(
        root.join("PRACTICE.txt"),
        "Disposable offline practice project. Sleep moves node_modules away; Restore brings it back. With Node installed, run node index.js to check. This synthetic dependency cannot be reinstalled from npm; the reinstall check should refuse it. No real project was copied.\n",
    )?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn practice_is_unique_outside_state_and_roundtrips() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let state = temp.path().join("state");
        let store = crate::store::Store::at(state)?;
        let root = practice_root(&store.home)?;
        assert!(!root.starts_with(&store.home));
        assert_ne!(root, practice_root(&store.home)?);
        let project = store.add(&root)?;
        let report = crate::scan::scan(&project);
        if crate::lifecycle::supported() {
            assert!(report.blockers.is_empty(), "{:?}", report.blockers);
            let before = fs::read(root.join("node_modules/dormant-practice/index.js"))?;
            let sleep = crate::lifecycle::review(&store, &project.id, "sleep")?;
            crate::lifecycle::execute(&store, &sleep)?;
            assert!(!root.join("node_modules").exists());
            let wake = crate::lifecycle::review(&store, &project.id, "wake")?;
            crate::lifecycle::execute(&store, &wake)?;
            assert_eq!(
                before,
                fs::read(root.join("node_modules/dormant-practice/index.js"))?
            );
        } else {
            assert!(!report.blockers.is_empty());
            assert!(crate::lifecycle::review(&store, &project.id, "sleep").is_err());
            assert!(
                root.join("node_modules/dormant-practice/index.js")
                    .is_file()
            );
        }
        Ok(())
    }
}
