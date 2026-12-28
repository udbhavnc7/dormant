use crate::{Project, Scan};
#[cfg(not(target_os = "linux"))]
use anyhow::Context;
use anyhow::{Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
#[cfg(not(target_os = "linux"))]
use std::io::Read;
use std::{fs, path::Path, process::Command};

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
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            bail!("Reparse points are not supported");
        }
        Ok(format!(
            "{}:{}",
            path.canonicalize()?.display(),
            m.creation_time()
        ))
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
        if root == home.home_dir() {
            bail!("The home directory cannot be registered");
        }
    }
    let lower = root.to_string_lossy().to_lowercase();
    if [
        "/usr",
        "/etc",
        "/var",
        "/bin",
        "/sbin",
        "/system",
        "c:\\windows",
        "c:\\program files",
    ]
    .iter()
    .any(|p| {
        lower == *p || lower.starts_with(&format!("{p}/")) || lower.starts_with(&format!("{p}\\"))
    }) {
        bail!("Protected system directory");
    }
    Ok(root)
}

pub fn manifests(root: &Path) -> Result<String> {
    let mut combined = Vec::new();
    for name in ["package.json", "package-lock.json"] {
        let p = root.join(name);
        identity(&p)?;
        if !p.is_file() {
            bail!("Missing {name}");
        }
        combined.extend(fs::read(p)?);
        combined.push(0);
    }
    let package: Value = serde_json::from_slice(&fs::read(root.join("package.json"))?)?;
    let lock: Value = serde_json::from_slice(&fs::read(root.join("package-lock.json"))?)?;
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
#[cfg(target_os = "linux")]
pub fn fingerprint(root: &Path) -> Result<(String, u64)> {
    let d = crate::fs_guard::Dir::open(root)?;
    let t = crate::fs_guard::tree(&d)?;
    Ok((t.digest, t.bytes))
}
#[cfg(not(target_os = "linux"))]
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
    let mut result = Scan { schema: 1, project: project.clone(), logical_bytes: None, tree_digest: None,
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
    let git = Command::new("git")
        .args(["-C"])
        .arg(&project.root)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output();
    match git {
        Ok(o) if o.status.success() => {
            if !o.stdout.is_empty() {
                result
                    .warnings
                    .push("Git has local changes; inspect with git status.".into());
            }
            let tracked = Command::new("git")
                .arg("-C")
                .arg(&project.root)
                .args(["ls-files", "-z", "--", "node_modules"])
                .output();
            match tracked {
                Ok(t) if t.status.success() && t.stdout.is_empty() => {}
                _ => result
                    .blockers
                    .push("Tracked candidate content or unresolved Git identity".into()),
            }
            result
                .warnings
                .push("Upstream and unpushed commits have not been assessed.".into());
        }
        _ => result
            .warnings
            .push("Git status unavailable or root is not a repository.".into()),
    }
    #[cfg(not(target_os="linux"))]
    result.blockers.push("Inspection only on this platform. Safe mutations currently require local Linux filesystems with /proc and renameat2 support.".into());
    result
}
