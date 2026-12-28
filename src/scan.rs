use crate::{Project, Scan};
#[cfg(not(any(target_os = "linux", windows)))]
use anyhow::Context;
use anyhow::{Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
#[cfg(not(any(target_os = "linux", windows)))]
use std::io::Read;
use std::{fs, path::Path};

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn identity(path: &Path) -> Result<String> {
    let m = fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() {
        bail!("Symbolic links are not supported");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!("{}:{}", m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        if m.is_dir() {
            crate::fs_guard::Dir::open(path)?.identity()
        } else {
            // Manifest validation uses no-follow pinned parent reads below.
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                bail!("Reparse points are unsupported");
            }
            Ok(format!(
                "{}:{}",
                path.canonicalize()?.display(),
                m.creation_time()
            ))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        bail!("Filesystem identity is unavailable")
    }
}

pub fn validate_root(path: &Path) -> Result<std::path::PathBuf> {
    identity(path)?;
    let root = path.canonicalize()?;
    if !root.is_dir() || root.parent().is_none() {
        bail!("Choose a project directory");
    }
    if let Some(home) = directories::UserDirs::new() {
        if home.home_dir().canonicalize().is_ok_and(|p| p == root) {
            bail!("The home directory cannot be registered");
        }
    }
    let lower = root
        .to_string_lossy()
        .trim_start_matches("\\\\?\\")
        .to_lowercase();
    if [
        "/usr",
        "/etc",
        "/var",
        "/bin",
        "/sbin",
        "/system",
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\programdata",
    ]
    .iter()
    .any(|p| {
        lower == *p || lower.starts_with(&format!("{p}/")) || lower.starts_with(&format!("{p}\\"))
    }) {
        bail!("Protected system directory");
    }
    #[cfg(windows)]
    for key in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
    ] {
        if let Some(path) = std::env::var_os(key) {
            let protected = std::path::PathBuf::from(path).canonicalize()?;
            let protected = protected
                .to_string_lossy()
                .trim_start_matches("\\\\?\\")
                .to_lowercase();
            if lower == protected || lower.starts_with(&format!("{protected}\\")) {
                bail!("Protected Windows system directory");
            }
        }
    }
    Ok(root)
}

pub fn manifests(root: &Path) -> Result<String> {
    #[cfg(any(target_os = "linux", windows))]
    let (package_bytes, lock_bytes) = {
        let d = crate::fs_guard::Dir::open(root)?;
        (
            d.read_file("package.json")?,
            d.read_file("package-lock.json")?,
        )
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    let (package_bytes, lock_bytes) = {
        identity(&root.join("package.json"))?;
        identity(&root.join("package-lock.json"))?;
        (
            fs::read(root.join("package.json"))?,
            fs::read(root.join("package-lock.json"))?,
        )
    };
    let mut combined = package_bytes.clone();
    combined.push(0);
    combined.extend(&lock_bytes);
    combined.push(0);
    let package: Value = serde_json::from_slice(&package_bytes)?;
    let lock: Value = serde_json::from_slice(&lock_bytes)?;
    if package.get("workspaces").is_some() {
        bail!("Workspaces are not supported");
    }
    if package.get("name") != lock.get("name") || package.get("version") != lock.get("version") {
        bail!("Manifest and lockfile identity mismatch");
    }
    if !matches!(lock["lockfileVersion"].as_u64(), Some(2 | 3)) {
        bail!("npm lockfile version 2 or 3 required");
    }
    if let Some(manager) = package["packageManager"].as_str() {
        if !manager.starts_with("npm@") {
            bail!("Only npm is supported");
        }
    }
    for key in ["dependencies", "devDependencies", "optionalDependencies"] {
        if let Some(deps) = package[key].as_object() {
            for value in deps.values().filter_map(Value::as_str) {
                if ["file:", "link:", "workspace:", "../", "./", "/"]
                    .iter()
                    .any(|p| value.starts_with(p))
                {
                    bail!("Local dependencies are not supported");
                }
            }
        }
    }
    if let Some(packages) = lock["packages"].as_object() {
        for item in packages.values() {
            if item["link"] == true
                || item["resolved"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("file:"))
            {
                bail!("Lockfile contains a local dependency or linked project");
            }
        }
    }
    Ok(digest(&combined))
}

// Bounded, deterministic inventory. Links are refused rather than traversed.
#[cfg(any(target_os = "linux", windows))]
pub fn fingerprint(root: &Path) -> Result<(String, u64)> {
    let d = crate::fs_guard::Dir::open(root)?;
    let t = crate::fs_guard::tree(&d)?;
    Ok((t.digest, t.bytes))
}
#[cfg(not(any(target_os = "linux", windows)))]
pub fn fingerprint(root: &Path) -> Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut count = 0;
    fn walk(
        root: &Path,
        at: &Path,
        hash: &mut Sha256,
        bytes: &mut u64,
        count: &mut usize,
        depth: usize,
    ) -> Result<()> {
        if depth > 64 {
            bail!("Directory depth limit exceeded");
        }
        let mut entries = fs::read_dir(at)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Cancelled during inventory");
            }
            *count += 1;
            if *count > 100_000 {
                bail!("Inventory limit exceeded");
            }
            let p = entry.path();
            let before = identity(&p)?;
            let m = fs::symlink_metadata(&p)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.dev() != fs::metadata(root)?.dev() {
                    bail!("Nested mount detected");
                }
                if m.is_file() && m.nlink() != 1 {
                    bail!("Hard-linked file detected");
                }
                hash.update((m.mode() & 0o111).to_le_bytes());
            }
            let relative = p
                .strip_prefix(root)?
                .to_str()
                .context("Non-UTF-8 path is unsupported")?;
            hash.update(relative.as_bytes());
            hash.update([0]);
            if entry.file_name() == ".git" {
                bail!("Nested repository detected");
            }
            if m.is_dir() {
                hash.update(b"directory");
                walk(root, &p, hash, bytes, count, depth + 1)?;
            } else if m.is_file() {
                hash.update(b"file");
                let mut file = fs::File::open(&p)?;
                let mut buffer = [0; 65536];
                loop {
                    if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                        bail!("Cancelled during inventory");
                    }
                    let n = file.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&buffer[..n]);
                }
                *bytes += m.len();
                let after = fs::metadata(&p)?;
                if after.len() != m.len() || after.modified()? != m.modified()? {
                    bail!("Tree changed while scanning");
                }
            } else {
                bail!("Special file detected");
            }
            if identity(&p)? != before {
                bail!("Object identity changed");
            }
        }
        Ok(())
    }
    identity(root)?;
    walk(root, root, &mut hash, &mut bytes, &mut count, 0)?;
    Ok((format!("{:x}", hash.finalize()), bytes))
}

pub fn scan(project: &Project) -> Scan {
    let mut result = Scan { git:Default::default(),items:vec![],schema: 1, project: project.clone(), logical_bytes: None, tree_digest: None,
        manifest_digest: None, blockers: vec![], warnings: vec!["Process activity is unknown; this is not proof of inactivity.".into()],
        protected: vec!["Source, manifests, lockfiles, Git metadata, secrets and all paths except top-level node_modules".into()], freed_bytes: 0 };
    if identity(&project.root).ok().as_deref() != Some(&project.identity) {
        result
            .blockers
            .push("Registered root identity changed".into());
        return result;
    }
    match manifests(&project.root) {
        Ok(d) => result.manifest_digest = Some(d),
        Err(e) => result.blockers.push(e.to_string()),
    }
    if project.state == "awake" {
        match fingerprint(&project.root.join("node_modules")) {
            Ok((d, b)) => {
                result.tree_digest = Some(d);
                result.logical_bytes = Some(b);
            }
            Err(e) => result.blockers.push(format!("Candidate blocked: {e}")),
        }
    }
    result.git = crate::git::inspect(&project.root);
    result.blockers.extend(result.git.blockers.clone());
    result.warnings.extend(result.git.warnings.clone());
    #[cfg(any(target_os = "linux", windows))]
    if project.state == "awake" && result.tree_digest.is_some() {
        if let Err(e) = crate::fs_guard::Dir::open(&project.root).and_then(|d| d.local_filesystem())
        {
            result.blockers.push(e.to_string());
        }
        if let Err(e) =
            crate::lifecycle::native::writers(project, &project.root.join("node_modules"))
        {
            result.blockers.push(e.to_string());
        }
        if let Err(e) = crate::fs_guard::Dir::open(&project.root.join("node_modules"))
            .and_then(|d| check_candidate(&d))
        {
            result.blockers.push(e.to_string());
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    result.blockers.push("Inspection only on this platform. Safe mutations require local NTFS on Windows or ext4/tmpfs on Linux.".into());
    result.items.push(crate::InventoryItem {
        path: "source, Git, manifests, lockfiles, secrets and all other paths".into(),
        classification: "Protected".into(),
        logical_bytes: None,
        allocated_bytes: None,
        reason: "Outside the exact top-level candidate".into(),
        evidence: vec![],
        remediation: None,
    });
    result.items.push(crate::InventoryItem{path:"node_modules".into(),classification:if project.state!="awake"{"Protected"}else if !result.blockers.is_empty(){"Blocked"}else if result.logical_bytes.is_none(){"Unknown"}else{"Eligible"}.into(),logical_bytes:result.logical_bytes,allocated_bytes:None,reason:if project.state!="awake"{"Managed snapshot; inspect lifecycle evidence".into()}else if result.blockers.is_empty(){"Eligible for reviewed reversible quarantine only; regeneration is unproven until rehearsal".into()}else{result.blockers.join("; ")},evidence:result.manifest_digest.iter().chain(result.tree_digest.iter()).cloned().collect(),remediation:Some("Resolve blockers and rescan. No glob or force flag can bypass safety checks.".into())});
    result
}

#[cfg(any(target_os = "linux", windows))]
fn check_candidate(root: &crate::fs_guard::Dir) -> Result<()> {
    fn walk(d: &crate::fs_guard::Dir, depth: usize, count: &mut usize) -> Result<()> {
        if depth > 64 {
            bail!("Candidate depth limit exceeded");
        }
        for (name, directory) in d.entries()? {
            *count += 1;
            if *count > 100_000 {
                bail!("Candidate entry limit exceeded");
            }
            let text = name.to_string_lossy().to_lowercase();
            if text.starts_with(".env")
                || text == ".npmrc"
                || [
                    ".db",
                    ".sqlite",
                    ".sqlite3",
                    ".onnx",
                    ".safetensors",
                    ".pt",
                    ".vdi",
                    ".vmdk",
                    ".parquet",
                ]
                .iter()
                .any(|s| text.ends_with(s))
                || ["user_uploads", "datasets"].contains(&text.as_str())
            {
                bail!(
                    "Suspicious private asset inside candidate: {}; manual review required",
                    crate::safe_text(&text)
                );
            }
            if directory {
                walk(&d.child(&name)?, depth + 1, count)?;
            }
        }
        Ok(())
    }
    let mut count = 0;
    walk(root, 0, &mut count)
}
