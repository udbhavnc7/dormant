use crate::{fs_guard::Dir, npm::Toolchain};
use anyhow::{Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub(crate) trait Installer {
    fn versions(&self, home: &Path) -> Result<Toolchain>;
    fn install(&self, stage: &Dir, home: &Path, cancel: &AtomicBool) -> Result<()>;
}
pub(crate) struct RealInstaller;
fn executable(name: &str) -> Result<PathBuf> {
    for path in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        if !path.is_absolute() {
            continue;
        }
        let p = path.join(name);
        if p.is_file() {
            return Ok(p.canonicalize()?);
        }
    }
    bail!("Required tool {name} is unavailable")
}
fn clean(
    cmd: &mut Command,
    home: &Path,
) -> Result<(tempfile::NamedTempFile, tempfile::NamedTempFile)> {
    let user = tempfile::NamedTempFile::new_in(home)?;
    let global = tempfile::NamedTempFile::new_in(home)?;
    let path = std::env::join_paths(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute()),
    )?;
    cmd.env_clear()
        .env("PATH", path)
        .env("HOME", home)
        .env("LANG", "C.UTF-8")
        .env("NPM_CONFIG_USERCONFIG", user.path())
        .env("NPM_CONFIG_GLOBALCONFIG", global.path())
        .env("NPM_CONFIG_REGISTRY", "https://registry.npmjs.org/")
        .env("NPM_CONFIG_IGNORE_SCRIPTS", "true")
        .env("NPM_CONFIG_UPDATE_NOTIFIER", "false");
    Ok((user, global))
}
impl Installer for RealInstaller {
    fn versions(&self, home: &Path) -> Result<Toolchain> {
        let node_path = executable("node")?;
        let npm_path = executable("npm")?;
        let version = |exe: &Path| -> Result<String> {
            let mut cmd = Command::new(exe);
            cmd.arg("--version").current_dir(home);
            let _configs = clean(&mut cmd, home)?;
            let out = cmd.output()?;
            if !out.status.success() {
                bail!("Unable to inspect installed toolchain");
            }
            let text = String::from_utf8(out.stdout)?.trim().to_string();
            if text.len() > 100
                || !text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
            {
                bail!("Unexpected version output");
            }
            Ok(text)
        };
        Ok(Toolchain {
            node: version(&node_path)?,
            npm: version(&npm_path)?,
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            node_path,
            npm_path,
        })
    }
    fn install(&self, stage: &Dir, home: &Path, cancel: &AtomicBool) -> Result<()> {
        let exe = executable("npm")?;
        let output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.path().join("install.log"))?;
        let mut cmd = Command::new(exe);
        cmd.args(["ci", "--ignore-scripts", "--no-audit", "--no-fund"])
            .current_dir(stage.path())
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output);
        let _configs = clean(&mut cmd, home)?;
        cmd.env("NPM_CONFIG_CACHE", ".cache");
        crate::npm::enable_cancellation()?;
        let mut child = cmd.spawn()?;
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    bail!("npm ci failed; staged evidence and install.log were preserved");
                }
                break;
            }
            if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(300) {
                let _ = child.kill();
                let _ = child.wait();
                bail!(
                    "Installation cancelled or timed out; source untouched and staging preserved"
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}
