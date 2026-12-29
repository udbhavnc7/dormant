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
        "rehearse" => {
            "Downloads a clean reinstall and compares it with the snapshot. Needs Node/npm and network. Does not free space."
        }
        "reclaim" => {
            "Permanently deletes the saved dependencies. Requires a matching reinstall check. Later restore needs npm and network; future downloads can fail."
        }
        _ => "Inspect the evidence before continuing. Esc returns without confirming.",
    }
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
