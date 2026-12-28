//! Local NTFS capabilities. Ancestors remain open without delete sharing, so
//! pathname operations cannot be redirected by moving a pinned ancestor.
//! Reparse points, hard links, alternate streams and concurrent writers fail closed.
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsStr, c_void},
    fs::{self, File, OpenOptions},
    io::Read,
    mem::{size_of, zeroed},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf},
    ptr::null_mut,
    sync::Arc,
};
type Handle = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Time {
    low: u32,
    high: u32,
}
#[repr(C)]
struct Info {
    attributes: u32,
    created: Time,
    accessed: Time,
    modified: Time,
    volume: u32,
    size_high: u32,
    size_low: u32,
    links: u32,
    index_high: u32,
    index_low: u32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandle(h: Handle, info: *mut Info) -> i32;
    fn GetFileInformationByHandleEx(h: Handle, class: i32, data: *mut c_void, size: u32) -> i32;
    fn SetFileInformationByHandle(h: Handle, class: i32, data: *const c_void, size: u32) -> i32;
    fn GetVolumeInformationByHandleW(
        h: Handle,
        name: *mut u16,
        len: u32,
        serial: *mut u32,
        max: *mut u32,
        flags: *mut u32,
        fs: *mut u16,
        fs_len: u32,
    ) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn LocalFree(p: Handle) -> Handle;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: i32,
        data: *mut c_void,
        size: u32,
        needed: *mut u32,
    ) -> i32;
    fn ConvertSidToStringSidW(sid: Handle, text: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        sd: *mut Handle,
        size: *mut u32,
    ) -> i32;
    fn GetSecurityDescriptorDacl(
        sd: Handle,
        present: *mut i32,
        acl: *mut Handle,
        defaulted: *mut i32,
    ) -> i32;
    fn GetSecurityInfo(
        h: Handle,
        kind: u32,
        security: u32,
        owner: *mut Handle,
        group: *mut Handle,
        dacl: *mut Handle,
        sacl: *mut Handle,
        sd: *mut Handle,
    ) -> u32;
    fn SetSecurityInfo(
        h: Handle,
        kind: u32,
        security: u32,
        owner: Handle,
        group: Handle,
        dacl: Handle,
        sacl: Handle,
    ) -> u32;
    fn EqualSid(a: Handle, b: Handle) -> i32;
    fn GetAce(acl: Handle, index: u32, ace: *mut Handle) -> i32;
}
fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}
fn win(ok: i32) -> Result<()> {
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
struct Local(Handle);
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn user() -> Result<Vec<usize>> {
    unsafe {
        let mut token = null_mut();
        win(OpenProcessToken(GetCurrentProcess(), 8, &mut token))?;
        let mut needed = 0;
        GetTokenInformation(token, 1, null_mut(), 0, &mut needed);
        let mut data = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
        let result = win(GetTokenInformation(
            token,
            1,
            data.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ));
        CloseHandle(token);
        result?;
        Ok(data)
    }
}
// SYSTEM and local Administrators are privileged principals, not other users.
// Both can already take ownership of files regardless of a user-only DACL.
unsafe fn privileged(sid: Handle) -> Result<bool> {
    unsafe {
        let mut text = null_mut();
        win(ConvertSidToStringSidW(sid, &mut text))?;
        let _text = Local(text.cast());
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        Ok(value == "S-1-5-18" || value == "S-1-5-32-544")
    }
}
fn single(name: &OsStr) -> Result<()> {
    let mut parts = Path::new(name).components();
    let text = name.to_string_lossy();
    if !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
        || text.contains([':', '\\', '/'])
        || text.ends_with(['.', ' '])
    {
        bail!("Expected one normal NTFS name without a stream suffix");
    }
    Ok(())
}
fn information(file: &File) -> Result<Info> {
    let mut i: Info = unsafe { zeroed() };
    unsafe {
        win(GetFileInformationByHandle(file.as_raw_handle(), &mut i))?;
    }
    if i.attributes & 0x400 != 0 {
        bail!("Reparse points, junctions and cloud placeholders are unsupported");
    }
    Ok(i)
}
fn id(i: &Info) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        i.volume, i.index_high, i.index_low, i.created.high, i.created.low
    )
}
fn opened(path: &Path, directory: bool, access: u32) -> Result<File> {
    let f = OpenOptions::new()
        .access_mode(access)
        .share_mode(if directory { 3 } else { 1 })
        .custom_flags(0x02000000 | 0x00200000)
        .open(path)?;
    let info = information(&f)?;
    if (info.attributes & 0x10 != 0) != directory {
        bail!("Filesystem object type changed");
    }
    if !directory && info.links != 1 {
        bail!("Hard-linked files are unsupported");
    }
    Ok(f)
}
pub struct Dir {
    file: Arc<File>,
    parents: Vec<Arc<File>>,
    path: PathBuf,
}
impl Dir {
    pub fn open(path: &Path) -> Result<Self> {
        let text = path.to_str().context("Non UTF-8 root")?;
        let text = text.strip_prefix("\\\\?\\").unwrap_or(text);
        let bytes = text.as_bytes();
        if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
            bail!("Only absolute local drive paths are supported; UNC/network paths are refused");
        }
        let mut at = PathBuf::from(&text[..3]);
        if unsafe { GetDriveTypeW(wide(at.as_os_str()).as_ptr()) } != 3 {
            bail!("Only fixed local NTFS volumes are supported");
        }
        let mut d = Self {
            file: Arc::new(opened(&at, true, 0x00120089)?),
            parents: vec![],
            path: at.clone(),
        };
        for part in Path::new(&text[3..]).components() {
            let Component::Normal(name) = part else {
                bail!("Non-normal path component");
            };
            single(name)?;
            at.push(name);
            d = d.child(name)?;
        }
        Ok(d)
    }
    pub fn child(&self, name: impl AsRef<OsStr>) -> Result<Self> {
        single(name.as_ref())?;
        let path = self.path.join(name.as_ref());
        let file = Arc::new(opened(&path, true, 0x00120089)?);
        let mut parents = self.parents.clone();
        parents.push(self.file.clone());
        Ok(Self {
            file,
            parents,
            path,
        })
    }
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }
    pub fn identity(&self) -> Result<String> {
        Ok(id(&information(&self.file)?))
    }
    pub fn device(&self) -> Result<u64> {
        Ok(information(&self.file)?.volume as u64)
    }
    pub fn local_filesystem(&self) -> Result<()> {
        let mut name = [0u16; 32];
        unsafe {
            win(GetVolumeInformationByHandleW(
                self.file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                name.as_mut_ptr(),
                name.len() as u32,
            ))?;
        }
        if String::from_utf16_lossy(
            &name[..name.iter().position(|n| *n == 0).unwrap_or(name.len())],
        ) != "NTFS"
        {
            bail!("This backend is validated for local NTFS only");
        }
        Ok(())
    }
    pub fn entries(&self) -> Result<Vec<(std::ffi::OsString, bool)>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let name = entry.file_name();
            single(&name)?;
            let m = fs::symlink_metadata(entry.path())?;
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                bail!("Reparse point in candidate");
            }
            out.push((name, m.is_dir()));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
    pub fn exists(&self, name: &str) -> Result<bool> {
        single(OsStr::new(name))?;
        match fs::symlink_metadata(self.path.join(name)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
    pub fn private(&self) -> Result<()> {
        unsafe {
            let u = user()?;
            let sid = *(u.as_ptr().cast::<Handle>());
            let (mut owner, mut acl, mut sd) = (null_mut(), null_mut(), null_mut());
            let code = GetSecurityInfo(
                self.file.as_raw_handle(),
                1,
                5,
                &mut owner,
                null_mut(),
                &mut acl,
                null_mut(),
                &mut sd,
            );
            if code != 0 {
                return Err(std::io::Error::from_raw_os_error(code as i32).into());
            }
            let _sd = Local(sd);
            if owner.is_null() || acl.is_null() {
                bail!("Private state needs an explicit owner and DACL");
            }
            if EqualSid(owner, sid) == 0 && !privileged(owner)? {
                bail!("Private state is owned by another user");
            }
            let count = *((acl.cast::<u16>()).add(2));
            if count == 0 {
                bail!("Private state DACL is empty");
            }
            for n in 0..count {
                let mut ace = null_mut();
                win(GetAce(acl, n as u32, &mut ace))?;
                if *ace.cast::<u8>() != 0 || EqualSid(ace.cast::<u8>().add(8).cast(), sid) == 0 {
                    let other = ace.cast::<u8>().add(8).cast();
                    if *ace.cast::<u8>() != 0 || !privileged(other)? {
                        bail!("Private state grants access to another unprivileged principal");
                    }
                }
            }
        }
        Ok(())
    }
    pub fn protect(&self) -> Result<()> {
        // This is called only for DORMANT's explicit state root or new vault directories.
        unsafe {
            let u = user()?;
            let sid = *(u.as_ptr().cast::<Handle>());
            let mut text = null_mut();
            win(ConvertSidToStringSidW(sid, &mut text))?;
            let _text = Local(text.cast());
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            let sid_text = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            let sddl = wide(OsStr::new(&format!("D:P(A;OICI;FA;;;{sid_text})")));
            let mut sd = null_mut();
            win(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut sd,
                null_mut(),
            ))?;
            let _sd = Local(sd);
            let (mut present, mut defaulted, mut acl) = (0, 0, null_mut());
            win(GetSecurityDescriptorDacl(
                sd,
                &mut present,
                &mut acl,
                &mut defaulted,
            ))?;
            // Reopen while ancestors are pinned; WRITE_DAC is not held during ordinary reads.
            let f = opened(&self.path, true, 0x000e0000)?;
            let code = SetSecurityInfo(
                f.as_raw_handle(),
                1,
                0x80000005,
                sid,
                null_mut(),
                acl,
                null_mut(),
            );
            if code != 0 {
                return Err(std::io::Error::from_raw_os_error(code as i32).into());
            }
        }
        self.private()
    }
    pub fn private_child(&self, name: &str) -> Result<Self> {
        self.private()?;
        single(OsStr::new(name))?;
        fs::create_dir(self.path.join(name))?;
        let d = self.child(name)?;
        d.protect()?;
        Ok(d)
    }
    pub fn sync(&self) -> Result<()> {
        // Windows does not offer an unprivileged equivalent of directory fsync.
        // Durable SQLite intent/outcome records plus NTFS recovery reconcile interrupted moves.
        self.local_filesystem()
    }
    pub fn rename(&self, name: &str, to: &Dir, target: &str, expected: &str) -> Result<()> {
        single(OsStr::new(name))?;
        single(OsStr::new(target))?;
        self.local_filesystem()?;
        to.local_filesystem()?;
        if self.device()? != to.device()? {
            bail!("Cross-volume moves are unsupported");
        }
        let object = opened(&self.path.join(name), true, 0x00130089)?;
        if id(&information(&object)?) != expected {
            bail!("Candidate identity changed before rename");
        }
        #[repr(C)]
        struct Rename {
            replace: u32,
            root: Handle,
            bytes: u32,
            name: [u16; 1],
        }
        let destination = to.path.join(target);
        let target = wide(destination.as_os_str());
        let offset = std::mem::offset_of!(Rename, name);
        // Kernel32 normalizes this as a Win32 string before passing it to NTFS.
        // Keep an explicit NUL even though FileNameLength excludes it.
        let len = size_of::<Rename>() + target.len() * 2;
        let mut buffer = vec![0usize; len.div_ceil(size_of::<usize>())];
        unsafe {
            let rename = buffer.as_mut_ptr().cast::<Rename>();
            (*rename).replace = 0;
            (*rename).root = null_mut();
            (*rename).bytes = ((target.len() - 1) * 2) as u32;
            std::ptr::copy_nonoverlapping(
                target.as_ptr(),
                buffer.as_mut_ptr().cast::<u8>().add(offset).cast(),
                target.len(),
            );
            win(SetFileInformationByHandle(
                object.as_raw_handle(),
                3,
                rename.cast(),
                len as u32,
            ))?;
        }
        if id(&information(&object)?) != expected {
            bail!("Moved object identity changed; recover required");
        }
        Ok(())
    }
    pub fn read_file(&self, name: &str) -> Result<Vec<u8>> {
        single(OsStr::new(name))?;
        let mut f = opened(&self.path.join(name), false, 0x80120089)?;
        let before = information(&f)?;
        if before.size_high != 0 || before.size_low > 8 * 1024 * 1024 {
            bail!("Oversized manifest");
        }
        no_streams(&f)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        unchanged(&before, &information(&f)?)?;
        Ok(data)
    }
    pub(crate) fn purge_modules(
        &self,
        expected: &str,
        digest: &str,
        checkpoint: &impl Fn(&str) -> Result<()>,
    ) -> Result<()> {
        self.private()?;
        {
            let child = self.child("node_modules")?;
            let t = tree(&child)?;
            if t.identity != expected || t.digest != digest {
                bail!("Reclaim evidence changed");
            }
        }
        self.remove("node_modules", true, Some(expected), checkpoint)
    }
    pub(crate) fn discard_generated(&self, checkpoint: &impl Fn(&str) -> Result<()>) -> Result<()> {
        self.private()?;
        for (name, directory) in self.entries()? {
            self.remove(
                name.to_str().context("Non UTF-8 entry")?,
                directory,
                None,
                checkpoint,
            )?;
        }
        Ok(())
    }
    fn remove(
        &self,
        name: &str,
        directory: bool,
        expected: Option<&str>,
        checkpoint: &impl Fn(&str) -> Result<()>,
    ) -> Result<()> {
        single(OsStr::new(name))?;
        let f = Arc::new(opened(&self.path.join(name), directory, 0x00130089)?);
        let info = information(&f)?;
        no_streams(&f)?;
        if expected.is_some_and(|i| id(&info) != i) {
            bail!("Delete identity changed");
        }
        if directory {
            let mut parents = self.parents.clone();
            parents.push(self.file.clone());
            let d = Dir {
                file: f.clone(),
                parents,
                path: self.path.join(name),
            };
            for (name, is_dir) in d.entries()? {
                d.remove(
                    name.to_str().context("Non UTF-8 entry")?,
                    is_dir,
                    None,
                    checkpoint,
                )?;
            }
        }
        checkpoint("unlink")?;
        let delete: u8 = 1;
        unsafe {
            win(SetFileInformationByHandle(
                f.as_raw_handle(),
                4,
                (&delete as *const u8).cast(),
                1,
            ))?;
        }
        drop(f);
        checkpoint("unlinked")?;
        Ok(())
    }
}
fn unchanged(a: &Info, b: &Info) -> Result<()> {
    if id(a) != id(b)
        || a.size_high != b.size_high
        || a.size_low != b.size_low
        || a.modified != b.modified
        || a.attributes != b.attributes
    {
        bail!("Object changed during inventory");
    }
    Ok(())
}
fn no_streams(f: &File) -> Result<()> {
    let mut buf = vec![0u64; 8192];
    unsafe {
        let directory = information(f)?.attributes & 0x10 != 0;
        let result = GetFileInformationByHandleEx(
            f.as_raw_handle(),
            7,
            buf.as_mut_ptr().cast(),
            (buf.len() * 8) as u32,
        );
        if result == 0 {
            let error = std::io::Error::last_os_error();
            if directory && error.raw_os_error() == Some(38) {
                return Ok(());
            }
            return Err(error.into());
        }
        if directory {
            bail!("Directory data streams are unsupported");
        }
        let p = buf.as_ptr().cast::<u8>();
        let next = *p.cast::<u32>();
        let len = *p.add(4).cast::<u32>() as usize;
        if next != 0 || len > 32 {
            bail!("Alternate data streams are unsupported");
        }
        let text =
            String::from_utf16_lossy(std::slice::from_raw_parts(p.add(24).cast::<u16>(), len / 2));
        if text != "::$DATA" {
            bail!("Alternate data stream detected");
        }
    }
    Ok(())
}
pub struct Tree {
    pub digest: String,
    pub bytes: u64,
    pub identity: String,
}
pub fn tree(root: &Dir) -> Result<Tree> {
    fn walk(
        d: &Dir,
        relative: &Path,
        device: u64,
        hash: &mut Sha256,
        bytes: &mut u64,
        count: &mut usize,
        depth: usize,
    ) -> Result<()> {
        if depth > 64 {
            bail!("Depth limit exceeded");
        }
        let before = information(&d.file)?;
        no_streams(&d.file)?;
        for (name, directory) in d.entries()? {
            if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Inventory cancelled");
            }
            *count += 1;
            if *count > 100_000 {
                bail!("Inventory limit exceeded");
            }
            if name == ".git" {
                bail!("Nested repository detected");
            }
            let rel = relative.join(&name);
            hash.update(rel.to_str().context("Non UTF-8 filename")?.as_bytes());
            hash.update([0]);
            if directory {
                let child = d.child(&name)?;
                if child.device()? != device {
                    bail!("Nested volume detected");
                }
                hash.update(b"d");
                walk(&child, &rel, device, hash, bytes, count, depth + 1)?;
            } else {
                let mut f = opened(&d.path.join(&name), false, 0x80120089)?;
                let before = information(&f)?;
                if before.volume as u64 != device {
                    bail!("Nested volume detected");
                }
                no_streams(&f)?;
                let len = ((before.size_high as u64) << 32) | before.size_low as u64;
                hash.update(b"f");
                hash.update(len.to_le_bytes());
                let mut chunk = [0u8; 65536];
                loop {
                    if crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                        bail!("Inventory cancelled");
                    }
                    let n = f.read(&mut chunk)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&chunk[..n]);
                }
                *bytes += len;
                unchanged(&before, &information(&f)?)?;
            }
        }
        unchanged(&before, &information(&d.file)?)?;
        Ok(())
    }
    root.local_filesystem()?;
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut count = 0;
    walk(
        root,
        Path::new(""),
        root.device()?,
        &mut hash,
        &mut bytes,
        &mut count,
        0,
    )?;
    Ok(Tree {
        digest: format!("{:x}", hash.finalize()),
        bytes,
        identity: root.identity()?,
    })
}
