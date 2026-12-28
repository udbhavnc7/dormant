#![cfg(windows)]
use dormant::{
    fs_guard::{Dir, tree},
    scan,
    store::Store,
};
use std::{fs, io::Write};

#[test]
fn ancestor_pins_prevent_path_redirection() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("project");
    fs::create_dir(&root).unwrap();
    let d = Dir::open(&root).unwrap();
    assert!(fs::rename(&root, t.path().join("replaced")).is_err());
    drop(d);
    fs::rename(&root, t.path().join("replaced")).unwrap();
}
#[test]
fn rename_preserves_identity_and_never_overwrites() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a");
    let b = t.path().join("b");
    fs::create_dir_all(a.join("node_modules/pkg")).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("node_modules/pkg/test.js"), "original").unwrap();
    let from = Dir::open(&a).unwrap();
    let to = Dir::open(&b).unwrap();
    let before = tree(&from.child("node_modules").unwrap()).unwrap();
    fs::create_dir(b.join("node_modules")).unwrap();
    fs::write(b.join("node_modules/keep"), "keep").unwrap();
    assert!(
        from.rename("node_modules", &to, "node_modules", &before.identity)
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(b.join("node_modules/keep")).unwrap(),
        "keep"
    );
    fs::remove_file(b.join("node_modules/keep")).unwrap();
    fs::remove_dir(b.join("node_modules")).unwrap();
    from.rename("node_modules", &to, "node_modules", &before.identity)
        .unwrap();
    let after = tree(&to.child("node_modules").unwrap()).unwrap();
    assert_eq!(before.identity, after.identity);
    assert_eq!(before.digest, after.digest);
}
#[test]
fn hardlinks_streams_and_writers_block_inventory() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("candidate");
    fs::create_dir(&root).unwrap();
    let file = root.join("test.js");
    fs::write(&file, "hello").unwrap();
    let d = Dir::open(&root).unwrap();
    let writer = fs::OpenOptions::new().write(true).open(&file).unwrap();
    assert!(tree(&d).is_err());
    drop(writer);
    fs::hard_link(&file, root.join("alias.js")).unwrap();
    assert!(tree(&d).is_err());
    fs::remove_file(root.join("alias.js")).unwrap();
    let mut stream = fs::File::create(root.join("test.js:secret")).unwrap();
    stream.write_all(b"private").unwrap();
    drop(stream);
    assert!(tree(&d).is_err());
}
#[test]
fn state_acl_is_private_and_manifest_writers_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let store = Store::at(t.path().join("state")).unwrap();
    Dir::open(&store.home).unwrap().private().unwrap();
    let root = t.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"test","version":"1"}"#,
    )
    .unwrap();
    fs::write(
        root.join("package-lock.json"),
        r#"{"name":"test","version":"1","lockfileVersion":3}"#,
    )
    .unwrap();
    assert!(scan::manifests(&root).is_ok());
    let writer = fs::OpenOptions::new()
        .write(true)
        .open(root.join("package.json"))
        .unwrap();
    assert!(scan::manifests(&root).is_err());
    drop(writer);
}
#[test]
fn junctions_and_unc_roots_are_refused() {
    assert!(Dir::open(std::path::Path::new(r"\\server\share\project")).is_err());
    let t = tempfile::tempdir().unwrap();
    let outside = t.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let link = t.path().join("junction");
    // Directory junctions do not require Developer Mode or symlink privilege.
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Dir::open(&link).is_err());
    fs::remove_dir(&link).unwrap();
}

#[test]
fn directory_streams_are_not_omitted_from_inventory() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("candidate");
    fs::create_dir(&root).unwrap();
    fs::write(root.with_extension("unused"), "unrelated").unwrap();
    let d = Dir::open(&root).unwrap();
    assert!(tree(&d).is_ok());
    let stream = std::path::PathBuf::from(format!("{}:hidden", root.display()));
    fs::write(stream, "private directory stream").unwrap();
    assert!(tree(&d).is_err());
}

#[test]
fn rename_filename_buffer_handles_every_alignment_and_spaces() {
    let t = tempfile::tempdir().unwrap();
    let source = t.path().join("source with spaces");
    fs::create_dir_all(source.join("node_modules/pkg")).unwrap();
    fs::write(source.join("node_modules/pkg/index.js"), "original").unwrap();
    let from = Dir::open(&source).unwrap();
    let before = tree(&from.child("node_modules").unwrap()).unwrap();
    for n in 0..8 {
        let target = t.path().join(format!("target {}z", "x".repeat(n)));
        fs::create_dir(&target).unwrap();
        let to = Dir::open(&target).unwrap();
        from.rename("node_modules", &to, "node_modules", &before.identity)
            .unwrap();
        to.rename("node_modules", &from, "node_modules", &before.identity)
            .unwrap();
        assert_eq!(
            tree(&from.child("node_modules").unwrap()).unwrap().digest,
            before.digest
        );
    }
}

#[test]
fn system_and_home_roots_are_protected_after_canonicalization() {
    let home = std::env::var_os("USERPROFILE").unwrap();
    assert!(scan::validate_root(std::path::Path::new(&home)).is_err());
    let system = std::env::var_os("SystemRoot").unwrap();
    assert!(scan::validate_root(std::path::Path::new(&system)).is_err());
}

#[test]
fn unrelated_nonempty_state_directory_is_not_repermissioned() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("unrelated");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("keep.txt"), "unrelated data").unwrap();
    assert!(Store::at(root.clone()).is_err());
    assert_eq!(
        fs::read_to_string(root.join("keep.txt")).unwrap(),
        "unrelated data"
    );
    assert!(!root.join("dormant.sqlite3").exists());
}
