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
    #[cfg(not(windows))]
    {
        let mut latest = Config::at(path.clone()).unwrap();
        latest.appearance.theme = "yuki".into();
        latest.save().unwrap();
        assert!(fs::read_to_string(path).unwrap().contains("keep me"));
    }
}
#[test]
fn controls_cannot_reach_display() {
    let s = dormant::safe_text("demo\u{1b}[2J\nroot");
    assert!(!s.contains('\u{1b}'));
    assert!(!s.contains('\n'));
}
