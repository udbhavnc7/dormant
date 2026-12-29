use crate::{Project, scan, store::Store};
use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
#[cfg(any(target_os = "linux", windows))]
use std::fs;
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn supported() -> bool {
    cfg!(any(target_os = "linux", windows))
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub restore_stage: Option<String>,
    pub id: String,
    pub project_id: String,
    pub state: String,
    pub direction: String,
    pub manifest_digest: String,
    pub tree_digest: String,
    pub candidate_identity: String,
    pub private_identity: Option<String>,
    pub bytes: u64,
    pub created: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub schema: u8,
    pub kind: String,
    pub project: Project,
    pub snapshot: Snapshot,
    pub source: PathBuf,
    pub quarantine: PathBuf,
    pub freed_bytes: u64,
    pub warnings: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    #[serde(default)]
    pub measured_free_space_delta: Option<i64>,
    #[serde(default)]
    pub measurement_estimate: bool,
    pub schema: u8,
    pub project: String,
    pub snapshot: String,
    pub state: String,
    pub logical_bytes: u64,
    pub freed_bytes: u64,
    pub next: Vec<String>,
}
pub fn active(store: &Store, id: &str) -> Result<Option<Snapshot>> {
    let json:Option<String>=store.db.query_row("SELECT r.document FROM snapshot_records r JOIN snapshots s ON s.id=r.snapshot_id WHERE s.project_id=?1 AND s.state!='awake'",[id],|r|r.get(0)).optional()?;
    json.map(|s| serde_json::from_str(&s).map_err(Into::into))
        .transpose()
}
pub fn snapshots(store: &Store) -> Result<Vec<Snapshot>> {
    let mut q = store
        .db
        .prepare("SELECT document FROM snapshot_records ORDER BY rowid DESC")?;
    let rows = q.query_map([], |r| r.get::<_, String>(0))?;
    rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
}
pub fn private_path(store: &Store, snapshot: &Snapshot) -> Result<PathBuf> {
    if snapshot.id.len() != 33
        || !snapshot.id.starts_with('s')
        || !snapshot.id[1..].bytes().all(|c| c.is_ascii_hexdigit())
    {
        bail!("Invalid snapshot identifier");
    }
    let directory = snapshot.restore_stage.as_deref().unwrap_or(&snapshot.id);
    if directory.len() != 33
        || !['s', 'r'].contains(&directory.chars().next().unwrap_or('!'))
        || !directory[1..].bytes().all(|c| c.is_ascii_hexdigit())
    {
        bail!("Invalid private directory identifier");
    }
    Ok(store
        .home
        .join("vault")
        .join(directory)
        .join("node_modules"))
}
pub fn save(
    store: &Store,
    s: &Snapshot,
    state: &str,
    intent: &str,
    result: Option<&str>,
) -> Result<()> {
    let tx = store.db.unchecked_transaction()?;
    tx.execute("INSERT INTO snapshots(id,project_id,state,manifest_digest,created_at) VALUES (?1,?2,?3,?4,datetime('now')) ON CONFLICT(id) DO UPDATE SET state=excluded.state",params![s.id,s.project_id,s.state,s.manifest_digest])?;
    tx.execute("INSERT INTO snapshot_records(snapshot_id,document) VALUES (?1,?2) ON CONFLICT(snapshot_id) DO UPDATE SET document=excluded.document",params![s.id,serde_json::to_string(s)?])?;
    tx.execute("INSERT INTO items(snapshot_id,relative_path,private_path,tree_digest,bytes,phase) SELECT ?1,'node_modules',?2,?3,?4,?5 WHERE NOT EXISTS(SELECT 1 FROM items WHERE snapshot_id=?1)",params![s.id,private_path(store,s)?.to_string_lossy(),s.tree_digest,s.bytes,s.state])?;
    tx.execute(
        "UPDATE items SET phase=?1 WHERE snapshot_id=?2",
        params![s.state, s.id],
    )?;
    tx.execute(
        "UPDATE projects SET state=?1 WHERE id=?2",
        params![state, s.project_id],
    )?;
    tx.execute(
        "INSERT INTO operations(project_id,snapshot_id,kind,intent,result) VALUES (?1,?2,?3,?4,?5)",
        params![s.project_id, s.id, s.direction, intent, result],
    )?;
    tx.commit()?;
    Ok(())
}
pub fn review(store: &Store, id: &str, kind: &str) -> Result<Plan> {
    if !supported() {
        bail!(
            "This platform supports inspection only; a supported native filesystem backend is required for mutations"
        );
    }
    let project = store.resolve(id)?;
    let report = scan::scan(&project);
    if !report.blockers.is_empty() && kind != "recover" {
        bail!("Safety refusal: {}", report.blockers.join("; "));
    }
    if scan::identity(&project.root)? != project.identity {
        bail!("Root identity changed");
    }
    let snapshot = if kind == "sleep" {
        if active(store, &project.id)?.is_some() {
            bail!("An active snapshot already exists; inspect recovery or wake");
        }
        Snapshot {
            restore_stage: None,
            id: format!("s{}", uuid::Uuid::new_v4().simple()),
            project_id: project.id.clone(),
            state: "planned".into(),
            direction: "sleep".into(),
            manifest_digest: report.manifest_digest.context("Manifest proof missing")?,
            tree_digest: report.tree_digest.context("Tree proof missing")?,
            candidate_identity: scan::identity(&project.root.join("node_modules"))?,
            private_identity: None,
            bytes: report.logical_bytes.context("Size unknown")?,
            created: now(),
        }
    } else if kind == "recover" {
        let _ = recovery(store, id, false)?;
        active(store, &project.id)?.context("No pending snapshot")?
    } else if ["wake", "rehearse", "reclaim"].contains(&kind) {
        let s = active(store, &project.id)?.context("No active snapshot")?;
        if kind == "rehearse" && s.state == "regenerable" {
            bail!("Purged contents cannot be rehearsed; use wake to regenerate");
        }
        if !["sleeping", "rehearsed", "regenerable"].contains(&s.state.as_str()) {
            bail!("Snapshot is {}; use recover before wake", s.state);
        }
        if s.manifest_digest != scan::manifests(&project.root)? {
            bail!("Lockfile or manifest changed; restore requires manual review");
        }
        if kind == "wake" && project.root.join("node_modules").try_exists()? {
            bail!("Restore destination is occupied; nothing will be overwritten");
        }
        if s.state != "regenerable"
            && scan::fingerprint(&private_path(store, &s)?)?.0 != s.tree_digest
        {
            bail!("Quarantined tree differs from the recorded snapshot");
        }
        if kind == "rehearse" || s.state == "regenerable" {
            let _ = crate::npm::requirements(store, id)?;
        }
        if kind == "reclaim" {
            let _ = crate::npm::reclaim_review(store, id)?;
        }
        s
    } else {
        bail!("Unsupported lifecycle action");
    };
    let quarantine = private_path(store, &snapshot)?;
    let action = if kind == "wake" && snapshot.state == "regenerable" {
        "regenerate"
    } else {
        kind
    };
    let mut warnings = report.warnings;
    if kind == "recover" {
        warnings.extend(report.blockers);
        warnings.push("Reconcile the journal with verified file identities. Conflicts preserve both paths. This action records state and never deletes or overwrites project contents.".into());
    }
    if ["rehearse", "regenerate"].contains(&action) {
        warnings.push("NETWORK REQUIRED: npm ci --ignore-scripts --no-audit --no-fund in a fresh private staging directory. Temporary installation and cache need additional disk space. No project config, tokens, private registries or lifecycle scripts are used.".into());
    }
    if action == "regenerate" {
        let r = crate::npm::historical_receipt(store, &snapshot)?;
        warnings.push(format!(
            "Recorded restoration requires Node {}, npm {}, platform {}. Paths: {} and {}",
            r.toolchain.node,
            r.toolchain.npm,
            r.toolchain.platform,
            r.toolchain.node_path.display(),
            r.toolchain.npm_path.display()
        ));
    }
    if action == "reclaim" {
        let proof = crate::npm::receipt(store, &snapshot)?;
        warnings.push(format!(
            "Snapshot {} · tree {} · rehearsal at {} · Node {} · npm {} · {}",
            snapshot.id,
            snapshot.tree_digest,
            proof.verified_at,
            proof.toolchain.node,
            proof.toolchain.npm,
            proof.toolchain.platform
        ));
        warnings.push("IRREVERSIBLE: permanently remove this exact quarantined snapshot. Future recovery requires network regeneration and matching tools. Local modifications will be lost. Type the full project ID to confirm.".into());
    }
    Ok(Plan {
        schema: 1,
        kind: action.into(),
        source: project.root.join("node_modules"),
        quarantine,
        project,
        snapshot,
        freed_bytes: 0,
        warnings,
    })
}
pub fn execute(store: &Store, plan: &Plan) -> Result<Receipt> {
    execute_with_checkpoint(store, plan, |_| Ok(()))
}
pub fn execute_with_checkpoint(
    store: &Store,
    plan: &Plan,
    checkpoint: impl Fn(&str) -> Result<()>,
) -> Result<Receipt> {
    checkpoint("reviewed")?;
    match plan.kind.as_str() {
        "recover" => return recovery_exact(store, &plan.project.id, &plan.snapshot.id),
        "reclaim" => return crate::npm::reclaim(store, &plan.project.id, &plan.snapshot.id),
        "regenerate" => return crate::npm::regenerate(store, &plan.project.id, &plan.snapshot.id),
        "rehearse" => {
            let r = crate::npm::rehearse(store, &plan.project.id, &plan.snapshot.id)?;
            return Ok(Receipt {
                schema: 1,
                project: plan.project.id.clone(),
                snapshot: r.snapshot,
                state: "rehearsed".into(),
                logical_bytes: plan.snapshot.bytes,
                freed_bytes: 0,
                measured_free_space_delta: None,
                measurement_estimate: false,
                next: vec!["wake".into(), "reclaim".into()],
            });
        }
        _ => {}
    }
    #[cfg(any(target_os = "linux", windows))]
    {
        native::execute(store, plan, checkpoint)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, plan, checkpoint);
        bail!("Inspection only on this platform")
    }
}
pub fn recovery(store: &Store, id: &str, commit: bool) -> Result<Receipt> {
    #[cfg(any(target_os = "linux", windows))]
    {
        native::recovery(store, id, commit, None)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, id, commit);
        bail!("Inspection only on this platform")
    }
}
pub fn recovery_exact(store: &Store, id: &str, expected: &str) -> Result<Receipt> {
    #[cfg(any(target_os = "linux", windows))]
    {
        native::recovery(store, id, true, Some(expected))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, id, expected);
        bail!("Inspection only on this platform")
    }
}

#[cfg(any(target_os = "linux", windows))]
pub(crate) mod native {
    use super::*;
    use crate::fs_guard::{Dir, tree};
    use fs2::FileExt;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    pub struct ProjectLock(fs::File);
    impl Drop for ProjectLock {
        fn drop(&mut self) {
            // Explicit unlock also releases a shared open-file description briefly
            // inherited by a concurrently spawned child before its exec.
            let _ = FileExt::unlock(&self.0);
        }
    }
    pub fn lock(store: &Store, id: &str) -> Result<ProjectLock> {
        if id.len() != 33 || !id.starts_with('p') || !id[1..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            bail!("Invalid registered project identity");
        }
        let home = Dir::open(&store.home)?;
        home.private()?;
        let path = store.home.join(format!("{id}.lock"));
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        options.mode(0o600).custom_flags(0x20000);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x00200000).share_mode(0);
        }
        let file = options.open(path)?;
        file.try_lock_exclusive()
            .context("Another operation holds the project lock")?;
        Ok(ProjectLock(file))
    }
    #[cfg(all(test, target_os = "linux"))]
    #[test]
    fn dropping_lock_releases_inherited_file_description() {
        let temporary = tempfile::tempdir().unwrap();
        let store = Store::at(temporary.path().join("state")).unwrap();
        let id = "p00000000000000000000000000000000";
        let guard = lock(&store, id).unwrap();
        // A duplicate shares the same flock description, as a forked child does.
        let inherited = guard.0.try_clone().unwrap();
        assert!(lock(&store, id).is_err());
        drop(guard);
        let next = lock(&store, id).unwrap();
        assert!(lock(&store, id).is_err());
        drop(inherited);
        assert!(lock(&store, id).is_err());
        drop(next);
        assert!(lock(&store, id).is_ok());
    }
    pub fn vault(store: &Store) -> Result<Dir> {
        let home = Dir::open(&store.home)?;
        home.private()?;
        let d = if home.exists("vault")? {
            home.child("vault")?
        } else {
            home.private_child("vault")?
        };
        d.private()?;
        for p in store.projects()? {
            if store.home.starts_with(&p.root) {
                bail!("Quarantine is inside a registered project");
            }
        }
        Ok(d)
    }
    pub fn guard_root(project: &Project) -> Result<Dir> {
        let d = Dir::open(&project.root)?;
        d.local_filesystem()?;
        if d.identity()? != project.identity {
            bail!("Root identity differs from registration");
        }
        Ok(d)
    }
    #[cfg(target_os = "linux")]
    pub fn writers(project: &Project, candidate: &std::path::Path) -> Result<()> {
        for process in fs::read_dir("/proc")? {
            let process = process?;
            if !process
                .file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
            {
                continue;
            }
            let cwd = fs::read_link(process.path().join("cwd")).ok();
            let cmd = fs::read(process.path().join("cmdline")).unwrap_or_default();
            let server = cmd.split(|b| *b == 0).next().is_some_and(|p| {
                let s = String::from_utf8_lossy(p);
                s.ends_with("/node") || s.ends_with("/npm") || s.ends_with("/python")
            });
            if server && cwd.as_ref().is_some_and(|p| p.starts_with(&project.root)) {
                bail!("A running runtime or package manager belongs to this project");
            }
            if let Ok(fds) = fs::read_dir(process.path().join("fd")) {
                for fd in fds.flatten() {
                    if fs::read_link(fd.path()).is_ok_and(|p| p.starts_with(candidate)) {
                        let info =
                            fs::read_to_string(process.path().join("fdinfo").join(fd.file_name()))
                                .unwrap_or_default();
                        for line in info.lines() {
                            if let Some(flags) = line.strip_prefix("flags:\t") {
                                if u64::from_str_radix(flags, 8).unwrap_or(3) & 3 != 0 {
                                    bail!("Known writer has an open dependency file");
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    #[cfg(windows)]
    pub fn writers(_project: &Project, _candidate: &std::path::Path) -> Result<()> {
        // The NTFS backend denies write/delete sharing while inventorying files.
        // Windows cannot prove that a project has no running process.
        Ok(())
    }
    pub fn execute(
        store: &Store,
        plan: &Plan,
        checkpoint: impl Fn(&str) -> Result<()>,
    ) -> Result<Receipt> {
        let _lock = lock(store, &plan.project.id)?;
        let fresh = review(store, &plan.project.id, &plan.kind)?;
        if fresh.snapshot.manifest_digest != plan.snapshot.manifest_digest
            || fresh.snapshot.tree_digest != plan.snapshot.tree_digest
            || fresh.project.identity != plan.project.identity
        {
            bail!("Reviewed plan is stale; review again");
        }
        let root = guard_root(&plan.project)?;
        let vault = vault(store)?;
        if root.device()? != vault.device()? {
            bail!("Quarantine is on a different filesystem; no copy/delete fallback is permitted");
        }
        writers(&plan.project, &plan.source)?;
        let mut s = plan.snapshot.clone();
        s.direction = plan.kind.clone();
        s.state = if plan.kind == "sleep" {
            "moving"
        } else {
            "restoring"
        }
        .into();
        save(store, &s, &s.state, "intent", None)?;
        let result = (|| -> Result<()> {
            checkpoint("intent")?;
            let target = if plan.kind == "sleep" {
                vault
                    .private_child(&s.id)
                    .context("Create private snapshot directory")?
            } else {
                vault
                    .child(s.restore_stage.as_deref().unwrap_or(&s.id))
                    .context("Open private snapshot directory")?
            };
            target.private()?;
            if let Some(expected) = &s.private_identity {
                if target.identity()? != *expected {
                    bail!("Snapshot directory identity changed");
                }
            }
            s.private_identity = Some(target.identity()?);
            save(store, &s, &s.state, "ready-to-rename", None)?;
            let from = if plan.kind == "sleep" { &root } else { &target };
            let to = if plan.kind == "sleep" { &target } else { &root };
            let object = from
                .child("node_modules")
                .context("Open source candidate")?;
            let before = tree(&object).context("Inventory source candidate")?;
            if before.digest != s.tree_digest || before.identity != s.candidate_identity {
                bail!("Snapshot changed immediately before operation");
            }
            if scan::manifests(&plan.project.root)? != s.manifest_digest
                || guard_root(&plan.project)?.identity()? != root.identity()?
                || self::vault(store)?.identity()? != vault.identity()?
            {
                bail!("Project changed during review");
            }
            drop(object);
            from.rename("node_modules", to, "node_modules", &s.candidate_identity)
                .context("Rename reviewed node_modules")?;
            checkpoint("rename")?;
            let after = tree(&to.child("node_modules").context("Open moved candidate")?)
                .context("Verify moved candidate")?;
            if after.digest != s.tree_digest || after.identity != s.candidate_identity {
                bail!("Recovery required: post-rename verification failed");
            }
            s.state = if plan.kind == "sleep" {
                "sleeping"
            } else {
                "awake"
            }
            .into();
            save(store, &s, &s.state, "complete", Some("verified"))?;
            checkpoint("commit")?;
            Ok(())
        })();
        if let Err(e) = result {
            s.state = "needs-recovery".into();
            save(
                store,
                &s,
                "needs-recovery",
                "interrupted",
                Some(&e.to_string()),
            )?;
            bail!("Recovery required for {}: {e:#}", plan.project.id);
        }
        Ok(receipt(&s))
    }
    fn receipt(s: &Snapshot) -> Receipt {
        Receipt {
            measured_free_space_delta: None,
            measurement_estimate: false,
            schema: 1,
            project: s.project_id.clone(),
            snapshot: s.id.clone(),
            state: s.state.clone(),
            logical_bytes: s.bytes,
            freed_bytes: 0,
            next: if s.state == "regenerable" {
                vec!["wake".into()]
            } else if s.state == "sleeping" {
                vec!["wake".into(), "rehearse".into()]
            } else {
                vec!["sleep".into()]
            },
        }
    }
    pub fn recovery(
        store: &Store,
        id: &str,
        commit: bool,
        expected: Option<&str>,
    ) -> Result<Receipt> {
        let p = store.resolve(id)?;
        let _lock = lock(store, &p.id)?;
        let mut s = active(store, &p.id)?.context("No pending snapshot")?;
        if expected.is_some_and(|id| id != s.id) {
            bail!("Reviewed snapshot changed before recovery");
        }
        if !["moving", "restoring", "reclaiming", "needs-recovery"].contains(&s.state.as_str()) {
            bail!("Snapshot has no interrupted rename to reconcile");
        }
        let root = guard_root(&p)?;
        let vault = vault(store)?;
        let original = root.exists("node_modules")?;
        let private_id = s.restore_stage.as_deref().unwrap_or(&s.id);
        let _ = private_path(store, &s)?;
        let private =
            vault.exists(private_id)? && vault.child(private_id)?.exists("node_modules")?;
        if !original && !private && s.direction == "reclaim" {
            let completed:bool=store.db.query_row("SELECT EXISTS(SELECT 1 FROM operations WHERE snapshot_id=?1 AND kind='reclaim' AND intent='purge-complete' AND result='verified absent')",[&s.id],|r|r.get(0))?;
            if completed {
                s.state = "regenerable".into();
                if commit {
                    save(
                        store,
                        &s,
                        "regenerable",
                        "reconcile",
                        Some("completed purge receipt verified"),
                    )?;
                }
                return Ok(receipt(&s));
            }
        }
        let object = match (original, private) {
            (true, false) => root.child("node_modules")?,
            (false, true) => {
                let parent = vault.child(private_id)?;
                if let Some(i) = &s.private_identity {
                    if parent.identity()? != *i {
                        bail!("Snapshot parent replaced");
                    }
                }
                parent.child("node_modules")?
            }
            (true, true) => bail!("Recovery conflict: both paths exist; preserving both"),
            (false, false) => {
                bail!("Recovery conflict: both paths missing; manual inspection required")
            }
        };
        let t = tree(&object)?;
        if t.identity != s.candidate_identity || t.digest != s.tree_digest {
            bail!("Recovery evidence differs; preserving all contents");
        }
        s.state = if original { "awake" } else { "sleeping" }.into();
        if commit {
            save(
                store,
                &s,
                &s.state,
                "reconcile",
                Some("verified identity and tree"),
            )?;
        }
        Ok(receipt(&s))
    }
}

#[cfg(all(test, any(target_os = "linux", windows)))]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store, Project) {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().join("project");
        fs::create_dir_all(r.join("node_modules/demo")).unwrap();
        fs::write(r.join("package.json"), r#"{"name":"demo","version":"1"}"#).unwrap();
        fs::write(
            r.join("package-lock.json"),
            r#"{"name":"demo","version":"1","lockfileVersion":3}"#,
        )
        .unwrap();
        fs::write(r.join("node_modules/demo/index.js"), "original").unwrap();
        fs::write(r.join("source.js"), "keep me").unwrap();
        let store = Store::at(t.path().join("state")).unwrap();
        let p = store.add(&r).unwrap();
        (t, store, p)
    }
    #[test]
    fn round_trip_preserves_entire_fixture() {
        let (_t, s, p) = setup();
        let before = scan::fingerprint(&p.root).unwrap();
        let plan = review(&s, &p.id, "sleep").unwrap();
        let receipt = execute(&s, &plan).unwrap();
        assert_eq!(receipt.freed_bytes, 0);
        assert!(!p.root.join("node_modules").exists());
        execute(&s, &review(&s, &p.id, "wake").unwrap()).unwrap();
        assert_eq!(before, scan::fingerprint(&p.root).unwrap());
        assert_eq!(s.resolve(&p.id).unwrap().state, "awake");
    }
    #[test]
    fn interrupted_sleep_and_wake_reconcile_every_boundary() {
        for action in ["sleep", "wake"] {
            for phase in ["intent", "rename", "commit"] {
                let (_t, s, p) = setup();
                if action == "wake" {
                    execute(&s, &review(&s, &p.id, "sleep").unwrap()).unwrap();
                }
                let plan = review(&s, &p.id, action).unwrap();
                assert!(
                    execute_with_checkpoint(&s, &plan, |at| if at == phase {
                        bail!("injected failure")
                    } else {
                        Ok(())
                    })
                    .is_err()
                );
                let receipt = recovery(&s, &p.id, true)
                    .with_context(|| format!("recovery after {action}/{phase}"))
                    .unwrap();
                assert!(matches!(receipt.state.as_str(), "awake" | "sleeping"));
                if receipt.state == "sleeping" {
                    execute(&s, &review(&s, &p.id, "wake").unwrap()).unwrap();
                }
                assert_eq!(
                    fs::read_to_string(p.root.join("node_modules/demo/index.js")).unwrap(),
                    "original"
                );
            }
        }
    }
    #[test]
    fn occupied_restore_and_stale_manifest_are_blocked() {
        let (_t, s, p) = setup();
        execute(&s, &review(&s, &p.id, "sleep").unwrap()).unwrap();
        fs::create_dir(p.root.join("node_modules")).unwrap();
        assert!(review(&s, &p.id, "wake").is_err());
        fs::remove_dir(p.root.join("node_modules")).unwrap();
        fs::write(
            p.root.join("package.json"),
            r#"{"name":"demo","version":"2"}"#,
        )
        .unwrap();
        assert!(review(&s, &p.id, "wake").is_err());
    }
    #[test]
    fn reviewed_tree_edit_refuses_move() {
        let (_t, s, p) = setup();
        let plan = review(&s, &p.id, "sleep").unwrap();
        fs::write(p.root.join("node_modules/demo/index.js"), "edited").unwrap();
        assert!(execute(&s, &plan).is_err());
        assert!(p.root.join("node_modules").exists());
    }
    #[test]
    fn held_writer_and_concurrent_operation_are_refused() {
        let (_t, s, p) = setup();
        let plan = review(&s, &p.id, "sleep").unwrap();
        let writer = fs::OpenOptions::new()
            .write(true)
            .open(p.root.join("node_modules/demo/index.js"))
            .unwrap();
        assert!(execute(&s, &plan).is_err());
        drop(writer);
        let lock = native::lock(&s, &p.id).unwrap();
        assert!(execute(&s, &plan).is_err());
        drop(lock);
        assert!(p.root.join("node_modules").exists());
    }
    #[test]
    fn root_swap_and_recovery_conflicts_preserve_all_files() {
        let (_t, s, p) = setup();
        let plan = review(&s, &p.id, "sleep").unwrap();
        let old = p.root.with_extension("old");
        fs::rename(&p.root, &old).unwrap();
        fs::create_dir(&p.root).unwrap();
        assert!(execute(&s, &plan).is_err());
        fs::remove_dir(&p.root).unwrap();
        fs::rename(&old, &p.root).unwrap();
        assert!(
            execute_with_checkpoint(&s, &plan, |phase| if phase == "rename" {
                bail!("stop after move")
            } else {
                Ok(())
            })
            .is_err()
        );
        fs::create_dir(p.root.join("node_modules")).unwrap();
        fs::write(p.root.join("node_modules/replacement.txt"), "keep").unwrap();
        assert!(recovery(&s, &p.id, true).is_err());
        assert_eq!(
            fs::read_to_string(p.root.join("node_modules/replacement.txt")).unwrap(),
            "keep"
        );
        assert!(
            private_path(&s, &active(&s, &p.id).unwrap().unwrap())
                .unwrap()
                .exists()
        );
    }
}
