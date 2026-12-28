use dormant::{
    scan,
    store::{Config, Store},
};
use std::fs;

fn fixture(root: &std::path::Path) {
    fs::create_dir_all(root.join("node_modules/demo")).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"test","version":"1.0.0"}"#,
    )
    .unwrap();
    fs::write(
        root.join("package-lock.json"),
        r#"{"name":"test","version":"1.0.0","lockfileVersion":3}"#,
    )
    .unwrap();
    fs::write(root.join("node_modules/demo/index.js"), "hello").unwrap();
}
#[test]
fn registration_is_idempotent_and_scan_does_not_change_content() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fixture(&root);
    let store = Store::at(temp.path().join("state")).unwrap();
    let before = scan::fingerprint(&root).unwrap();
    let p = store.add(&root).unwrap();
    let again = store.add(&root).unwrap();
    assert_eq!(p.id, again.id);
    let report = scan::scan(&p);
    assert_eq!(report.logical_bytes, Some(5));
    assert_eq!(report.freed_bytes, 0);
    if !dormant::lifecycle::supported() {
        assert!(!report.blockers.is_empty());
    }
    assert_eq!(before, scan::fingerprint(&root).unwrap());
}
#[test]
fn changed_lockfile_fails_identity_check() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    fs::write(
        temp.path().join("package-lock.json"),
        r#"{"name":"other","version":"1.0.0","lockfileVersion":3}"#,
    )
    .unwrap();
    assert!(scan::manifests(temp.path()).is_err());
}
#[test]
fn local_dependency_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    fs::write(
        temp.path().join("package.json"),
        r#"{"name":"test","version":"1.0.0","dependencies":{"other":"file:../other"}}"#,
    )
    .unwrap();
    assert!(scan::manifests(temp.path()).is_err());
}
#[test]
fn ambiguous_names_require_id_or_path() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a/demo");
    let b = temp.path().join("b/demo");
    fixture(&a);
    fixture(&b);
    let store = Store::at(temp.path().join("state")).unwrap();
    let p = store.add(&a).unwrap();
    store.add(&b).unwrap();
    assert!(
        store
            .resolve("demo")
            .unwrap_err()
            .to_string()
            .contains("Ambiguous")
    );
    assert_eq!(store.resolve(&p.id).unwrap().root, p.root);
}
#[test]
fn nested_repository_and_hardlinks_are_blocked() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    fs::create_dir(temp.path().join("node_modules/demo/.git")).unwrap();
    assert!(scan::fingerprint(&temp.path().join("node_modules")).is_err());
}
#[cfg(unix)]
#[test]
fn external_symlink_and_hardlink_are_blocked() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    std::os::unix::fs::symlink("/", temp.path().join("node_modules/escape")).unwrap();
    assert!(scan::fingerprint(&temp.path().join("node_modules")).is_err());
    fs::remove_file(temp.path().join("node_modules/escape")).unwrap();
    fs::hard_link(
        temp.path().join("node_modules/demo/index.js"),
        temp.path().join("node_modules/copy.js"),
    )
    .unwrap();
    assert!(scan::fingerprint(&temp.path().join("node_modules")).is_err());
}
#[test]
fn config_preserves_unknown_keys_and_refuses_concurrent_edit() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("appearance.toml");
    let mut config = Config::at(path.clone()).unwrap();
    config.appearance.theme = "yuki".into();
    config.save().unwrap();
    assert_eq!(Config::at(path.clone()).unwrap().appearance.theme, "yuki");
    fs::write(&path, "theme = 'sakura'\ncustom = 'keep me'\n").unwrap();
    assert!(config.save().is_err());
    {
        let mut latest = Config::at(path.clone()).unwrap();
        latest.appearance.theme = "yuki".into();
        latest.save().unwrap();
        assert!(fs::read_to_string(path).unwrap().contains("keep me"));
    }
}
#[test]
fn json_commands_are_single_values_and_mutations_refuse_pipes() {
    let root = tempfile::tempdir().unwrap();
    let executable = env!("CARGO_BIN_EXE_dormant");
    for args in [
        vec!["scan", "--json"],
        vec!["theme", "list", "--json"],
        vec!["theme", "set", "invalid", "--json"],
        vec!["sleep", "unknown", "--json"],
    ] {
        let output = std::process::Command::new(executable)
            .args(&args)
            .env("DORMANT_DATA_DIR", root.path().join("state"))
            .env("DORMANT_CONFIG_DIR", root.path().join("config"))
            .output()
            .unwrap();
        assert!(!output.stdout.contains(&0x1b));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["schema"], 1);
        if args[0] == "sleep" {
            assert_eq!(output.status.code(), Some(3));
        }
        if args.contains(&"invalid") {
            assert_eq!(output.status.code(), Some(2));
        }
    }
}
#[test]
fn config_preview_and_invalid_saved_theme_do_not_write() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("appearance.toml");
    fs::write(&path, "theme='missing-scene'\ncustom='keep'\n").unwrap();
    let before = fs::read(&path).unwrap();
    let mut c = Config::at(path.clone()).unwrap();
    assert_eq!(c.appearance.theme, "sakura");
    assert!(c.warning.is_some());
    c.appearance.theme = "yuki".into();
    drop(c);
    assert_eq!(before, fs::read(path).unwrap());
}
#[test]
fn git_tracking_and_missing_upstream_are_separate_from_source_changes() {
    let t = tempfile::tempdir().unwrap();
    fixture(t.path());
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(t.path())
            .args(args)
            .output()
            .unwrap()
    };
    assert!(git(&["init", "-q", "-b", "main"]).status.success());
    fs::write(t.path().join(".gitignore"), "node_modules/\n").unwrap();
    assert!(
        git(&["add", "package.json", "package-lock.json", ".gitignore"])
            .status
            .success()
    );
    assert!(
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "fixture"
        ])
        .status
        .success()
    );
    let before = fs::metadata(t.path().join(".git/index"))
        .unwrap()
        .modified()
        .unwrap();
    let state = dormant::git::inspect(t.path());
    assert_eq!(state.tracked_candidate, Some(false));
    assert!(state.upstream.is_none() && state.ahead.is_none());
    assert_eq!(
        before,
        fs::metadata(t.path().join(".git/index"))
            .unwrap()
            .modified()
            .unwrap()
    );
    assert!(
        git(&["add", "-f", "node_modules/demo/index.js"])
            .status
            .success()
    );
    assert_eq!(
        dormant::git::inspect(t.path()).tracked_candidate,
        Some(true)
    );
}
#[test]
fn controls_cannot_reach_display() {
    let s = dormant::safe_text("demo\u{1b}[2J\nroot");
    assert!(!s.contains('\u{1b}'));
    assert!(!s.contains('\n'));
}
