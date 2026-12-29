use super::*;
use crate::{adapters::npm::Installer, fs_guard::Dir};
use std::fs;
struct Fake {
    fail: bool,
    edited: bool,
    version: &'static str,
}
impl Default for Fake {
    fn default() -> Self {
        Self {
            fail: false,
            edited: false,
            version: "fixture",
        }
    }
}
impl Installer for Fake {
    fn versions(&self, _: &Path) -> Result<Toolchain> {
        Ok(Toolchain {
            node: self.version.into(),
            npm: self.version.into(),
            platform: "fixture".into(),
            node_path: "/fixture/node".into(),
            npm_path: "/fixture/npm".into(),
        })
    }
    fn install(&self, d: &Dir, _: &Path, cancel: &AtomicBool) -> Result<()> {
        if self.fail || cancel.load(std::sync::atomic::Ordering::Relaxed) {
            bail!("injected installer failure");
        }
        fs::create_dir_all(d.path().join("node_modules/demo"))?;
        fs::write(
            d.path().join("node_modules/demo/index.js"),
            if self.edited { "different" } else { "original" },
        )?;
        Ok(())
    }
}
fn setup() -> (tempfile::TempDir, Store, crate::Project) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("project");
    fs::create_dir_all(root.join("node_modules/demo")).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#,
    )
    .unwrap();
    fs::write(root.join("package-lock.json"),r#"{"name":"fixture","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}},"node_modules/demo":{"version":"1.0.0","resolved":"https://registry.npmjs.org/demo/-/demo-1.0.0.tgz","integrity":"sha512-fixture"}}}"#).unwrap();
    fs::write(root.join("node_modules/demo/index.js"), "original").unwrap();
    fs::write(root.join(".env"), "fixture secret").unwrap();
    let store = Store::at(t.path().join("state")).unwrap();
    let p = store.add(&root).unwrap();
    (t, store, p)
}
fn sleep(s: &Store, p: &crate::Project) {
    lifecycle::execute(s, &lifecycle::review(s, &p.id, "sleep").unwrap()).unwrap();
}
#[test]
fn complete_fake_regeneration_matches_original_fixture() {
    let (_t, s, p) = setup();
    let before = scan::fingerprint(&p.root).unwrap();
    sleep(&s, &p);
    rehearse_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
    let r = reclaim_fake(&s, &p.id, &Fake::default(), |_| Ok(())).unwrap();
    assert_eq!(r.state, "regenerable");
    assert!(!p.root.join("node_modules").exists());
    regenerate_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
    assert_eq!(before, scan::fingerprint(&p.root).unwrap());
}
#[test]
fn installer_failure_and_content_mismatch_keep_quarantine() {
    for fake in [
        Fake {
            fail: true,
            ..Default::default()
        },
        Fake {
            edited: true,
            ..Default::default()
        },
    ] {
        let (_t, s, p) = setup();
        sleep(&s, &p);
        let snap = lifecycle::active(&s, &p.id).unwrap().unwrap();
        assert!(rehearse_fake(&s, &p.id, &fake, &AtomicBool::new(false)).is_err());
        assert_eq!(
            scan::fingerprint(&lifecycle::private_path(&s, &snap).unwrap())
                .unwrap()
                .0,
            snap.tree_digest
        );
        assert!(reclaim_review(&s, &p.id).is_err());
    }
}
#[test]
fn failed_regeneration_preserves_source_and_regenerable_state() {
    let (_t, s, p) = setup();
    sleep(&s, &p);
    rehearse_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
    reclaim_fake(&s, &p.id, &Fake::default(), |_| Ok(())).unwrap();
    assert!(
        regenerate_fake(
            &s,
            &p.id,
            &Fake {
                fail: true,
                ..Default::default()
            },
            &AtomicBool::new(false)
        )
        .is_err()
    );
    assert_eq!(s.resolve(&p.id).unwrap().state, "regenerable");
    assert_eq!(
        fs::read_to_string(p.root.join(".env")).unwrap(),
        "fixture secret"
    );
    assert!(!p.root.join("node_modules").exists());
}
#[test]
fn changed_toolchain_and_occupied_source_block_reclaim() {
    let (_t, s, p) = setup();
    sleep(&s, &p);
    rehearse_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
    assert!(
        reclaim_fake(
            &s,
            &p.id,
            &Fake {
                version: "changed",
                ..Default::default()
            },
            |_| Ok(())
        )
        .is_err()
    );
    fs::create_dir(p.root.join("node_modules")).unwrap();
    fs::write(p.root.join("node_modules/user.txt"), "keep").unwrap();
    assert!(reclaim_fake(&s, &p.id, &Fake::default(), |_| Ok(())).is_err());
    assert_eq!(
        fs::read_to_string(p.root.join("node_modules/user.txt")).unwrap(),
        "keep"
    );
}
#[test]
fn stale_receipt_blocks_reclaim_but_historical_receipt_remains_usable() {
    let (_t, s, p) = setup();
    sleep(&s, &p);
    let mut r = rehearse_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
    r.verified_at = lifecycle::now() - 172800;
    let json = serde_json::to_string(&r).unwrap();
    s.db.execute(
        "UPDATE rehearsals SET result=?1,evidence_digest=?2",
        rusqlite::params![json, scan::digest(json.as_bytes())],
    )
    .unwrap();
    assert!(reclaim_review(&s, &p.id).is_err());
    let snapshot = lifecycle::active(&s, &p.id).unwrap().unwrap();
    assert!(receipt_impl(&s, &snapshot, false).is_ok());
}
#[test]
fn reclaim_interruptions_never_touch_protected_source() {
    for attempt in 0..20 {
        for phase in ["intent", "unlink", "purged", "purge-recorded"] {
            let (_t, s, p) = setup();
            sleep(&s, &p);
            rehearse_fake(&s, &p.id, &Fake::default(), &AtomicBool::new(false)).unwrap();
            assert!(
                reclaim_fake(&s, &p.id, &Fake::default(), |at| if at == phase {
                    bail!("injected reclaim interruption")
                } else {
                    Ok(())
                })
                .is_err()
            );
            assert_eq!(
                fs::read_to_string(p.root.join(".env")).unwrap(),
                "fixture secret"
            );
            let recovered = lifecycle::recovery(&s, &p.id, true);
            if phase == "purged" {
                assert!(
                    recovered.is_err(),
                    "attempt {attempt}, phase {phase}: recovery unexpectedly succeeded"
                );
            } else {
                assert!(
                    recovered.is_ok(),
                    "attempt {attempt}, phase {phase}: recovery failed: {recovered:?}"
                );
            }
        }
    }
}
#[test]
fn unsafe_registry_and_lifecycle_scripts_are_refused() {
    let (_t, _s, p) = setup();
    let lock = p.root.join("package-lock.json");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(
        &lock,
        text.replace("https://registry.npmjs.org/", "https://private.invalid/"),
    )
    .unwrap();
    assert!(approved_sources(&p.root).is_err());
    fs::write(
        &lock,
        text.replace(
            "\"version\":\"1.0.0\",\"resolved\"",
            "\"version\":\"1.0.0\",\"hasInstallScript\":true,\"resolved\"",
        ),
    )
    .unwrap();
    assert!(approved_sources(&p.root).is_err());
}
fn rehearse_fake(s: &Store, id: &str, i: &impl Installer, c: &AtomicBool) -> Result<Rehearsal> {
    let snapshot = lifecycle::active(s, id)?.context("No snapshot")?;
    native::rehearse(s, id, &snapshot.id, i, c)
}
fn reclaim_fake(
    s: &Store,
    id: &str,
    i: &impl Installer,
    h: impl Fn(&str) -> Result<()>,
) -> Result<lifecycle::Receipt> {
    let snapshot = lifecycle::active(s, id)?.context("No snapshot")?;
    native::reclaim(s, id, &snapshot.id, i, h)
}
fn regenerate_fake(
    s: &Store,
    id: &str,
    i: &impl Installer,
    c: &AtomicBool,
) -> Result<lifecycle::Receipt> {
    let snapshot = lifecycle::active(s, id)?.context("No snapshot")?;
    native::regenerate(s, id, &snapshot.id, i, c)
}
