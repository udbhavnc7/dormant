//! Linux capability boundary. All mutations are relative to pinned directory handles.
use anyhow::{Context, Result, bail};
use rustix::fs::{self as rfs, AtFlags, Mode, OFlags, RenameFlags};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::fd::{AsRawFd, OwnedFd},
    path::{Component, Path, PathBuf},
};

pub struct Dir {
    fd: OwnedFd,
}
impl Dir {
    pub fn entries(&self) -> Result<Vec<(std::ffi::OsString, bool)>> {
        let mut out = Vec::new();
        for e in fs::read_dir(self.path())? {
            let e = e?;
            let name = e.file_name();
            let stat = rfs::statat(&self.fd, &name, AtFlags::SYMLINK_NOFOLLOW)?;
            out.push((name, stat.st_mode & 0o170000 == 0o040000));
        }
        Ok(out)
    }
    pub fn open(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            bail!("Directory capability requires an absolute path");
        }
        let mut d = Self {
            fd: rfs::open(
                "/",
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )?,
        };
        for part in path.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(n) => d = d.child(n)?,
                _ => bail!("Non-normal directory component"),
            }
        }
        Ok(d)
    }
    pub fn child(&self, name: impl AsRef<std::ffi::OsStr>) -> Result<Self> {
        let n = Path::new(name.as_ref());
        single(n)?;
        Ok(Self {
            fd: rfs::openat(
                &self.fd,
                n,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )?,
        })
    }
    pub fn private_child(&self, name: &str) -> Result<Self> {
        single(Path::new(name))?;
        rfs::mkdirat(&self.fd, name, Mode::from_raw_mode(0o700))?;
        self.sync()?;
        self.child(name)
    }
    pub fn identity(&self) -> Result<String> {
        let s = rfs::fstat(&self.fd)?;
        Ok(format!("{}:{}", s.st_dev, s.st_ino))
    }
    pub fn device(&self) -> Result<u64> {
        Ok(rfs::fstat(&self.fd)?.st_dev)
    }
    pub fn local_filesystem(&self) -> Result<()> {
        let kind = rfs::fstatfs(&self.fd)?.f_type as u64;
        if ![0xef53, 0x01021994].contains(&kind) {
            bail!(
                "Filesystem is not in the validated ext4/tmpfs capability set; inspection remains available"
            );
        }
        Ok(())
    }
    pub fn private(&self) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        let s = rfs::fstat(&self.fd)?;
        let owner = fs::metadata("/proc/self")?.uid();
        if s.st_uid != owner || s.st_mode & 0o077 != 0 {
            bail!("Quarantine must be owned by this user and accessible only to this user");
        }
        Ok(())
    }
    pub fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.fd.as_raw_fd()))
    }
    pub fn sync(&self) -> Result<()> {
        rfs::fsync(&self.fd)?;
        Ok(())
    }
    pub fn rename(&self, name: &str, to: &Dir, target: &str, expected: &str) -> Result<()> {
        single(Path::new(name))?;
        single(Path::new(target))?;
        if self.device()? != to.device()? {
            bail!("Cross-volume quarantine is not supported");
        }
        if self.child(name)?.identity()? != expected {
            bail!("Candidate identity changed immediately before rename");
        }
        rfs::renameat_with(&self.fd, name, &to.fd, target, RenameFlags::NOREPLACE)?;
        self.sync()?;
        to.sync()?;
        if to.child(target)?.identity()? != expected {
            bail!("Recovery required: moved identity differs from reviewed object");
        }
        Ok(())
    }
    pub fn exists(&self, name: &str) -> Result<bool> {
        single(Path::new(name))?;
        match rfs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
    pub fn read_file(&self, name: &str) -> Result<Vec<u8>> {
        single(Path::new(name))?;
        let fd = rfs::openat(
            &self.fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let before = rfs::fstat(&fd)?;
        if before.st_mode & 0o170000 != 0o100000
            || before.st_nlink != 1
            || before.st_size > 8 * 1024 * 1024
        {
            bail!("Unsafe or oversized manifest");
        }
        let mut f = fs::File::from(fd);
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        let after = rfs::fstat(&f)?;
        if before.st_mtime != after.st_mtime
            || before.st_mtime_nsec != after.st_mtime_nsec
            || before.st_ctime != after.st_ctime
            || before.st_ctime_nsec != after.st_ctime_nsec
            || before.st_size != after.st_size
        {
            bail!("Manifest changed while reading");
        }
        Ok(bytes)
    }
    /// Only lifecycle code receives this deletion capability. No source path is accepted.
    pub(crate) fn purge_modules(
        &self,
        expected: &str,
        digest: &str,
        checkpoint: &impl Fn(&str) -> Result<()>,
    ) -> Result<()> {
        self.private()?;
        let candidate = self.child("node_modules")?;
        let before = tree(&candidate)?;
        if before.identity != expected || before.digest != digest {
            bail!("Reclaim tree differs from the fresh rehearsal");
        }
        purge_contents(&candidate, candidate.device()?, checkpoint)?;
        if self.child("node_modules")?.identity()? != expected {
            bail!("Reclaim candidate was replaced");
        }
        rfs::unlinkat(&self.fd, "node_modules", AtFlags::REMOVEDIR)?;
        self.sync()?;
        Ok(())
    }
    pub(crate) fn discard_generated(&self, checkpoint: &impl Fn(&str) -> Result<()>) -> Result<()> {
        self.private()?;
        purge_contents(self, self.device()?, checkpoint)
    }
}
fn purge_contents(dir: &Dir, device: u64, checkpoint: &impl Fn(&str) -> Result<()>) -> Result<()> {
    let entries = fs::read_dir(dir.path())?.collect::<std::io::Result<Vec<_>>>()?;
    for entry in entries {
        checkpoint("unlink")?;
        let name = entry.file_name();
        single(Path::new(&name))?;
        let before = rfs::statat(&dir.fd, &name, AtFlags::SYMLINK_NOFOLLOW)?;
        if before.st_dev != device {
            bail!("Nested mount blocks removal");
        }
        let directory = before.st_mode & 0o170000 == 0o040000;
        if directory {
            let child = dir.child(&name)?;
            if child.identity()? != format!("{}:{}", before.st_dev, before.st_ino) {
                bail!("Directory changed before removal");
            }
            purge_contents(&child, device, checkpoint)?;
        } else if before.st_mode & 0o170000 == 0o100000 {
            if before.st_nlink != 1 {
                bail!("Hard link blocks removal");
            }
        } else if before.st_mode & 0o170000 != 0o120000 {
            bail!("Special file blocks removal");
        }
        let after = rfs::statat(&dir.fd, &name, AtFlags::SYMLINK_NOFOLLOW)?;
        if before.st_dev != after.st_dev || before.st_ino != after.st_ino {
            bail!("Object replaced before removal");
        }
        rfs::unlinkat(
            &dir.fd,
            &name,
            if directory {
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            },
        )?;
        checkpoint("unlinked")?;
    }
    dir.sync()?;
    Ok(())
}
fn single(path: &Path) -> Result<()> {
    let mut c = path.components();
    if !matches!(c.next(), Some(Component::Normal(_))) || c.next().is_some() {
        bail!("Expected exactly one relative path component");
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Tree {
    pub digest: String,
    pub bytes: u64,
    pub identity: String,
}
pub fn tree(dir: &Dir) -> Result<Tree> {
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut count = 0;
    fn walk(
        d: &Dir,
        root: &Dir,
        relative: &Path,
        hash: &mut Sha256,
        bytes: &mut u64,
        count: &mut usize,
        depth: usize,
    ) -> Result<()> {
        if depth > 64 {
            bail!("Directory depth limit exceeded");
        }
        let mut entries = fs::read_dir(d.path())?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Cancelled during inventory");
            }
            *count += 1;
            if *count > 100_000 {
                bail!("Inventory limit exceeded");
            }
            let name = e.file_name();
            single(Path::new(&name))?;
            if name == ".git" {
                bail!("Nested repository detected");
            }
            let rel = relative.join(&name);
            let text = rel.to_str().context("Non UTF-8 path")?;
            let before = rfs::statat(&d.fd, &name, AtFlags::SYMLINK_NOFOLLOW)?;
            if before.st_dev != root.device()? {
                bail!("Nested mount detected");
            }
            hash.update(text.as_bytes());
            hash.update([0]);
            let ty = before.st_mode & 0o170000;
            match ty {
                0o040000 => {
                    hash.update(b"d");
                    let child = d.child(&name)?;
                    if child.identity()? != format!("{}:{}", before.st_dev, before.st_ino) {
                        bail!("Directory replaced during inventory");
                    }
                    walk(&child, root, &rel, hash, bytes, count, depth + 1)?;
                }
                0o100000 => {
                    if before.st_nlink != 1 {
                        bail!("Hard-linked files are unsupported");
                    }
                    let fd = rfs::openat(
                        &d.fd,
                        &name,
                        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )?;
                    let opened = rfs::fstat(&fd)?;
                    if opened.st_dev != before.st_dev || opened.st_ino != before.st_ino {
                        bail!("File identity changed");
                    }
                    hash.update(b"f");
                    hash.update((before.st_mode & 0o111).to_le_bytes());
                    hash.update(before.st_size.to_le_bytes());
                    let mut file = fs::File::from(fd);
                    let mut chunk = [0; 65536];
                    loop {
                        if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                            bail!("Cancelled during inventory");
                        }
                        let n = file.read(&mut chunk)?;
                        if n == 0 {
                            break;
                        }
                        hash.update(&chunk[..n]);
                    }
                    *bytes += before.st_size as u64;
                    let after = rfs::fstat(&file)?;
                    if after.st_size != before.st_size
                        || after.st_mtime != before.st_mtime
                        || after.st_mtime_nsec != before.st_mtime_nsec
                        || after.st_ctime != before.st_ctime
                        || after.st_ctime_nsec != before.st_ctime_nsec
                    {
                        bail!("File changed during inventory");
                    }
                }
                0o120000 => {
                    // npm's .bin links are permitted only as relative links to regular files in this tree.
                    if !relative.components().any(|c| c.as_os_str() == ".bin") {
                        bail!("Only verified internal .bin links are supported");
                    }
                    let target = fs::read_link(d.path().join(&name))?;
                    if target.is_absolute() {
                        bail!("External link detected");
                    }
                    let mut normal = relative.to_path_buf();
                    for part in target.components() {
                        match part {
                            Component::Normal(n) => normal.push(n),
                            Component::CurDir => {}
                            Component::ParentDir => {
                                if !normal.pop() {
                                    bail!("Link escapes candidate");
                                }
                            }
                            _ => bail!("Invalid link"),
                        }
                    }
                    let parent = root.child_path(normal.parent().context("Invalid bin link")?)?;
                    let file = normal.file_name().context("Invalid bin link")?;
                    let fd = rfs::openat(
                        &parent.fd,
                        file,
                        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )?;
                    let s = rfs::fstat(fd)?;
                    if s.st_mode & 0o170000 != 0o100000
                        || s.st_dev != root.device()?
                        || s.st_nlink != 1
                    {
                        bail!("Unsafe bin link target");
                    }
                    hash.update(b"l");
                    hash.update(target.as_os_str().as_encoded_bytes());
                }
                _ => bail!("Special file detected"),
            }
            let after = rfs::statat(&d.fd, &name, AtFlags::SYMLINK_NOFOLLOW)?;
            if before.st_dev != after.st_dev || before.st_ino != after.st_ino {
                bail!("Tree identity changed");
            }
        }
        Ok(())
    }
    walk(
        dir,
        dir,
        Path::new(""),
        &mut hash,
        &mut bytes,
        &mut count,
        0,
    )?;
    Ok(Tree {
        digest: format!("{:x}", hash.finalize()),
        bytes,
        identity: dir.identity()?,
    })
}
impl Dir {
    fn child_path(&self, path: &Path) -> Result<Dir> {
        let mut d = Self {
            fd: rustix::io::dup(&self.fd)?,
        };
        for n in path.components() {
            if let Component::Normal(n) = n {
                d = d.child(n)?;
            } else {
                bail!("Invalid relative directory");
            }
        }
        Ok(d)
    }
}
