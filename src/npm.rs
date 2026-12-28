//! Single-package npm restoration. Adapters can install into private staging, never the source root.
use crate::{
    lifecycle::{self, Snapshot},
    scan,
    store::Store,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
pub static CANCEL: AtomicBool = AtomicBool::new(false);
pub fn enable_cancellation() -> Result<()> {
    static HANDLER: std::sync::OnceLock<std::result::Result<(), String>> =
        std::sync::OnceLock::new();
    if let Err(e) = HANDLER.get_or_init(|| {
        ctrlc::set_handler(|| CANCEL.store(true, std::sync::atomic::Ordering::Relaxed))
            .map_err(|e| e.to_string())
    }) {
        bail!("Unable to install cancellation handler: {e}");
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Toolchain {
    pub node: String,
    pub npm: String,
    pub platform: String,
    pub node_path: PathBuf,
    pub npm_path: PathBuf,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rehearsal {
    pub schema: u8,
    pub snapshot: String,
    pub tree_digest: String,
    pub manifest_digest: String,
    pub candidate_identity: String,
    pub toolchain: Toolchain,
    pub verified_at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Requirements {
    pub schema: u8,
    pub project: String,
    pub snapshot: String,
    pub registry: String,
    pub command: Vec<String>,
    pub network_required: bool,
    pub minimum_temporary_bytes: u64,
    pub warning: String,
}
pub fn requirements(store: &Store, id: &str) -> Result<Requirements> {
    if !lifecycle::supported() {
        bail!(
            "Inspection only on this platform; restoration requires a supported filesystem backend"
        );
    }
    let p = store.resolve(id)?;
    let s = lifecycle::active(store, &p.id)?.context("Put the project to sleep first")?;
    if !["sleeping", "rehearsed", "regenerable"].contains(&s.state.as_str()) {
        bail!("Snapshot requires recovery before restoration");
    }
    if scan::manifests(&p.root)? != s.manifest_digest {
        bail!("Manifest changed since snapshot");
    }
    approved_sources(&p.root)?;
    Ok(Requirements{schema:1,project:p.id,snapshot:s.id,registry:"https://registry.npmjs.org/".into(),command:vec!["npm".into(),"ci".into(),"--ignore-scripts".into(),"--no-audit".into(),"--no-fund".into()],network_required:true,minimum_temporary_bytes:s.bytes,warning:"Temporary installation plus cache needs additional disk space beyond this lower bound. Network access, available packages and a matching toolchain are required. Lifecycle scripts, tokens, project configuration and private registries are refused.".into()})
}
pub fn approved_sources(root: &Path) -> Result<()> {
    if root.join(".npmrc").try_exists()? {
        bail!("Project .npmrc is unsupported; quarantine-only use is available");
    }
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("package-lock.json"))?)?;
    let packages = lock["packages"]
        .as_object()
        .context("A packages map is required for restoration")?;
    for (path, p) in packages {
        if path.is_empty() {
            continue;
        }
        if !path.starts_with("node_modules/") || p["link"] == true {
            bail!("Unsupported linked or local package");
        }
        let source = p["resolved"]
            .as_str()
            .context("Package has no registry source")?;
        if !source.starts_with("https://registry.npmjs.org/")
            || source.contains('?')
            || source.contains('#')
        {
            bail!("Private, credentialed or unsupported registry source");
        }
        if !p["integrity"]
            .as_str()
            .is_some_and(|s| s.starts_with("sha512-") || s.starts_with("sha256-"))
        {
            bail!("Package integrity proof is missing");
        }
        if p["hasInstallScript"] == true {
            bail!("Dependency requires lifecycle scripts; quarantine-only use is available");
        }
    }
    Ok(())
}
pub fn receipt(store: &Store, snapshot: &Snapshot) -> Result<Rehearsal> {
    receipt_impl(store, snapshot, true)
}
pub fn historical_receipt(store: &Store, snapshot: &Snapshot) -> Result<Rehearsal> {
    receipt_impl(store, snapshot, false)
}
fn receipt_impl(store: &Store, snapshot: &Snapshot, fresh: bool) -> Result<Rehearsal> {
    let (json,digest):(String,String)=store.db.query_row("SELECT result,evidence_digest FROM rehearsals WHERE snapshot_id=?1 ORDER BY verified_at DESC LIMIT 1",[&snapshot.id],|r|Ok((r.get(0)?,r.get(1)?))).context("No successful rehearsal is recorded")?;
    if scan::digest(json.as_bytes()) != digest {
        bail!("Rehearsal receipt integrity check failed");
    }
    let r: Rehearsal = serde_json::from_str(&json)?;
    if r.snapshot != snapshot.id
        || r.tree_digest != snapshot.tree_digest
        || r.manifest_digest != snapshot.manifest_digest
        || r.candidate_identity != snapshot.candidate_identity
    {
        bail!("Rehearsal receipt does not match this snapshot");
    }
    if (fresh && lifecycle::now().saturating_sub(r.verified_at) > 24 * 60 * 60)
        || r.verified_at > lifecycle::now() + 60
    {
        bail!("Rehearsal receipt is stale; rehearse again");
    }
    Ok(r)
}
pub fn rehearse(store: &Store, id: &str, expected: &str) -> Result<Rehearsal> {
    #[cfg(any(target_os = "linux", windows))]
    {
        native::rehearse(store, id, expected, &native::RealInstaller, &CANCEL)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, id, expected);
        bail!("Inspection only on this platform")
    }
}
pub fn reclaim(store: &Store, id: &str, expected: &str) -> Result<lifecycle::Receipt> {
    enable_cancellation()?;
    #[cfg(any(target_os = "linux", windows))]
    {
        native::reclaim(store, id, expected, &native::RealInstaller, |_| {
            if CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Cancellation requested")
            } else {
                Ok(())
            }
        })
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, id, expected);
        bail!("Inspection only on this platform")
    }
}
pub fn regenerate(store: &Store, id: &str, expected: &str) -> Result<lifecycle::Receipt> {
    #[cfg(any(target_os = "linux", windows))]
    {
        native::regenerate(store, id, expected, &native::RealInstaller, &CANCEL)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (store, id, expected);
        bail!("Inspection only on this platform")
    }
}
pub fn reclaim_review(store: &Store, id: &str) -> Result<serde_json::Value> {
    let p = store.resolve(id)?;
    let s = lifecycle::active(store, &p.id)?.context("No active snapshot")?;
    if s.state != "rehearsed" {
        bail!("A successful fresh rehearsal is required before reclaim");
    }
    let r = receipt(store, &s)?;
    let req = requirements(store, id)?;
    Ok(
        serde_json::json!({"schema":1,"project":p.id,"snapshot":s.id,"tree_fingerprint":s.tree_digest,"rehearsal":r,"requirements":req,"logical_bytes":s.bytes,"irreversible":"Quarantined dependency files will be permanently removed. Local modifications cannot be recovered unless independently backed up. Source files are protected. Future recovery requires regeneration; registry and toolchain availability are not guaranteed."}),
    )
}

#[cfg(any(target_os = "linux", windows))]
mod native {
    use super::*;
    use crate::adapters::npm::Installer;
    pub(super) use crate::adapters::npm::RealInstaller;
    use crate::{
        fs_guard::{Dir, tree},
        lifecycle::native::{guard_root, lock, vault, writers},
    };
    use rusqlite::params;
    use std::{fs, io::Write};
    fn stage(store: &Store, s: &Snapshot, root: &Dir) -> Result<(String, Dir)> {
        let parent = vault(store)?;
        let id = format!("r{}", uuid::Uuid::new_v4().simple());
        let d = parent.private_child(&id)?;
        let package = root.read_file("package.json")?;
        let lock = root.read_file("package-lock.json")?;
        let mut proof = package.clone();
        proof.push(0);
        proof.extend(&lock);
        proof.push(0);
        if scan::digest(&proof) != s.manifest_digest {
            bail!("Pinned manifests differ from snapshot");
        }
        for (name, bytes) in [("package.json", package), ("package-lock.json", lock)] {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(d.path().join(name))?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        d.sync()?;
        Ok((id, d))
    }
    fn cleanup(d: &Dir) {
        let _ = d.discard_generated(&|_| Ok(()));
    }
    pub(super) fn rehearse(
        store: &Store,
        id: &str,
        expected: &str,
        installer: &impl Installer,
        cancel: &AtomicBool,
    ) -> Result<Rehearsal> {
        let req = requirements(store, id)?;
        let p = store.resolve(&req.project)?;
        let _lock = lock(store, &p.id)?;
        let mut s = lifecycle::active(store, &p.id)?.context("No snapshot")?;
        if s.id != expected {
            bail!("Reviewed snapshot changed; review again");
        }
        if !["sleeping", "rehearsed"].contains(&s.state.as_str()) {
            bail!("Only intact quarantined snapshots can be rehearsed");
        }
        let root = guard_root(&p)?;
        let parent = vault(store)?.child(s.restore_stage.as_deref().unwrap_or(&s.id))?;
        if Some(parent.identity()?) != s.private_identity {
            bail!("Private directory identity changed");
        }
        let original = tree(&parent.child("node_modules")?)?;
        if original.identity != s.candidate_identity || original.digest != s.tree_digest {
            bail!("Quarantined contents have changed");
        }
        writers(&p, &lifecycle::private_path(store, &s)?)?;
        if fs2::available_space(&store.home)? < s.bytes.saturating_mul(2) {
            bail!("Insufficient free space for installation and temporary cache");
        }
        let toolchain = installer.versions(&store.home)?;
        let (stage_id, d) = stage(store, &s, &root)?;
        s.direction = "rehearse".into();
        s.state = "sleeping".into();
        lifecycle::save(store, &s, &s.state, "install-intent", Some(&stage_id))?;
        if let Err(e) = installer.install(&d, &store.home, cancel) {
            lifecycle::save(
                store,
                &s,
                &s.state,
                "rehearsal-failed",
                Some(&e.to_string()),
            )?;
            bail!(
                "{e}; staging: {}",
                store.home.join("vault").join(stage_id).display()
            );
        }
        let generated = tree(&d.child("node_modules")?)?;
        if generated.digest != s.tree_digest
            || scan::manifests(&p.root)? != s.manifest_digest
            || tree(&parent.child("node_modules")?)?.digest != s.tree_digest
        {
            bail!(
                "Rehearsal mismatch: contents, links or executable permissions differ; quarantine remains intact; staging {stage_id}"
            );
        }
        let receipt = Rehearsal {
            schema: 1,
            snapshot: s.id.clone(),
            tree_digest: s.tree_digest.clone(),
            manifest_digest: s.manifest_digest.clone(),
            candidate_identity: s.candidate_identity.clone(),
            toolchain,
            verified_at: lifecycle::now(),
        };
        let json = serde_json::to_string(&receipt)?;
        store.db.execute("INSERT INTO rehearsals(snapshot_id,evidence_digest,verified_at,result) VALUES (?1,?2,?3,?4)",params![s.id,scan::digest(json.as_bytes()),receipt.verified_at,json])?;
        s.state = "rehearsed".into();
        lifecycle::save(
            store,
            &s,
            "rehearsed",
            "rehearsal-complete",
            Some("exact tree match"),
        )?;
        cleanup(&d);
        Ok(receipt)
    }
    pub(super) fn reclaim(
        store: &Store,
        id: &str,
        expected: &str,
        installer: &impl Installer,
        checkpoint: impl Fn(&str) -> Result<()>,
    ) -> Result<lifecycle::Receipt> {
        let _ = reclaim_review(store, id)?;
        let p = store.resolve(id)?;
        let _lock = lock(store, &p.id)?;
        let mut s = lifecycle::active(store, &p.id)?.context("No snapshot")?;
        if s.id != expected {
            bail!("Reviewed snapshot changed; review again");
        }
        let receipt = super::receipt(store, &s)?;
        let root = guard_root(&p)?;
        if root.exists("node_modules")? {
            bail!("Original destination is occupied; replacement content is protected");
        }
        if installer.versions(&store.home)? != receipt.toolchain {
            bail!("Toolchain changed; a new rehearsal is required");
        }
        if scan::manifests(&p.root)? != s.manifest_digest {
            bail!("Manifest changed");
        }
        let parent = vault(store)?.child(s.restore_stage.as_deref().unwrap_or(&s.id))?;
        if Some(parent.identity()?) != s.private_identity {
            bail!("Private snapshot directory changed");
        }
        writers(&p, &lifecycle::private_path(store, &s)?)?;
        let before = fs2::available_space(&store.home).ok();
        s.direction = "reclaim".into();
        s.state = "reclaiming".into();
        lifecycle::save(store, &s, "reclaiming", "purge-intent", None)?;
        let result = (|| -> Result<()> {
            checkpoint("intent")?;
            parent.purge_modules(&s.candidate_identity, &s.tree_digest, &|phase| {
                if phase == "unlink" {
                    lifecycle::save(store, &s, "reclaiming", "unlink-intent", None)?;
                }
                if phase == "unlinked" {
                    lifecycle::save(
                        store,
                        &s,
                        "reclaiming",
                        "unlink-outcome",
                        Some("observed removed"),
                    )?;
                }
                checkpoint(phase)
            })?;
            checkpoint("purged")?;
            lifecycle::save(
                store,
                &s,
                "reclaiming",
                "purge-complete",
                Some("verified absent"),
            )?;
            checkpoint("purge-recorded")?;
            s.state = "regenerable".into();
            lifecycle::save(
                store,
                &s,
                "regenerable",
                "complete",
                Some("regeneration required"),
            )?;
            Ok(())
        })();
        if let Err(e) = result {
            s.state = "needs-recovery".into();
            lifecycle::save(
                store,
                &s,
                "needs-recovery",
                "reclaim-interrupted",
                Some(&e.to_string()),
            )?;
            bail!("Recovery required: {e}; never delete an occupied source directory");
        }
        let delta = before
            .zip(fs2::available_space(&store.home).ok())
            .map(|(a, b)| (b as i128 - a as i128).clamp(i64::MIN as i128, i64::MAX as i128) as i64);
        Ok(lifecycle::Receipt {
            schema: 1,
            project: p.id,
            snapshot: s.id,
            state: s.state,
            logical_bytes: s.bytes,
            freed_bytes: delta.map(|d| d.max(0) as u64).unwrap_or(0),
            measured_free_space_delta: delta,
            measurement_estimate: true,
            next: vec!["wake".into()],
        })
    }
    pub(super) fn regenerate(
        store: &Store,
        id: &str,
        expected: &str,
        installer: &impl Installer,
        cancel: &AtomicBool,
    ) -> Result<lifecycle::Receipt> {
        let _ = requirements(store, id)?;
        let p = store.resolve(id)?;
        let _lock = lock(store, &p.id)?;
        let mut s = lifecycle::active(store, &p.id)?.context("No snapshot")?;
        if s.id != expected {
            bail!("Reviewed snapshot changed; review again");
        }
        if s.state != "regenerable" {
            bail!("Snapshot is not regenerable");
        }
        let receipt = super::receipt_impl(store, &s, false)?;
        if installer.versions(&store.home)? != receipt.toolchain {
            bail!("Recorded toolchain is unavailable; source remains untouched");
        }
        let root = guard_root(&p)?;
        if root.exists("node_modules")? {
            bail!("Restore destination is occupied");
        }
        let (stage_id, d) = stage(store, &s, &root)?;
        installer.install(&d, &store.home, cancel)?;
        let generated = tree(&d.child("node_modules")?)?;
        if generated.digest != s.tree_digest {
            bail!("Regenerated contents differ; staging preserved and source untouched");
        }
        if scan::manifests(&p.root)? != s.manifest_digest
            || guard_root(&p)?.identity()? != root.identity()?
        {
            bail!("Project changed during regeneration");
        }
        s.restore_stage = Some(stage_id);
        s.private_identity = Some(d.identity()?);
        s.candidate_identity = generated.identity;
        s.direction = "regenerate".into();
        s.state = "restoring".into();
        lifecycle::save(store, &s, "restoring", "rename-intent", None)?;
        if let Err(e) = d.rename("node_modules", &root, "node_modules", &s.candidate_identity) {
            s.state = "needs-recovery".into();
            lifecycle::save(
                store,
                &s,
                "needs-recovery",
                "regenerate-interrupted",
                Some(&e.to_string()),
            )?;
            bail!("Recovery required: {e}");
        }
        if tree(&root.child("node_modules")?)?.digest != s.tree_digest {
            bail!("Recovery required: post-restore verification failed");
        }
        s.state = "awake".into();
        lifecycle::save(
            store,
            &s,
            "awake",
            "regeneration-complete",
            Some("verified"),
        )?;
        cleanup(&d);
        Ok(lifecycle::Receipt {
            schema: 1,
            project: p.id,
            snapshot: s.id,
            state: s.state,
            logical_bytes: s.bytes,
            freed_bytes: 0,
            measured_free_space_delta: None,
            measurement_estimate: false,
            next: vec!["sleep".into()],
        })
    }
}

#[cfg(all(test, any(target_os = "linux", windows)))]
#[path = "npm_tests.rs"]
mod tests;
