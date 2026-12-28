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
        let p = path.join(if cfg!(windows) && name == "node" {
            "node.exe"
        } else {
            name
        });
        if p.is_file() {
            return Ok(p.canonicalize()?);
        }
    }
    bail!("Required tool {name} is unavailable")
}
// Node 22 cannot load a CLI entry script through Windows verbatim paths.
// Keep canonical identities in receipts; normalize only external-process arguments.
fn tool_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str().and_then(|p| p.strip_prefix("\\\\?\\")) {
        return PathBuf::from(text);
    }
    path.to_owned()
}
fn npm_command(node: &Path, npm: &Path) -> Command {
    if cfg!(windows) {
        let mut c = Command::new(tool_path(node));
        c.arg(tool_path(npm));
        c
    } else {
        Command::new(tool_path(npm))
    }
}
fn npm_executable(node: &Path) -> Result<PathBuf> {
    if cfg!(windows) {
        let p = node
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Node path has no parent"))?
            .join("node_modules/npm/bin/npm-cli.js");
        if p.is_file() {
            return Ok(p.canonicalize()?);
        }
        bail!("npm-cli.js is unavailable beside node.exe; install a standard Node.js distribution");
    }
    executable("npm")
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
        .env("HOME", tool_path(home))
        .env("LANG", "C.UTF-8")
        .env("NPM_CONFIG_USERCONFIG", tool_path(user.path()))
        .env("NPM_CONFIG_GLOBALCONFIG", tool_path(global.path()))
        .env("NPM_CONFIG_REGISTRY", "https://registry.npmjs.org/")
        .env("NPM_CONFIG_IGNORE_SCRIPTS", "true")
        .env("NPM_CONFIG_UPDATE_NOTIFIER", "false");
    #[cfg(windows)]
    {
        for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("USERPROFILE", tool_path(home));
    }
    Ok((user, global))
}
impl Installer for RealInstaller {
    fn versions(&self, home: &Path) -> Result<Toolchain> {
        let node_path = executable("node")?;
        let npm_path = npm_executable(&node_path)?;
        let version = |exe: &Path| -> Result<String> {
            let mut cmd = if exe == npm_path {
                npm_command(&node_path, &npm_path)
            } else {
                Command::new(tool_path(exe))
            };
            cmd.arg("--version").current_dir(tool_path(home));
            let _configs = clean(&mut cmd, home)?;
            let out = cmd.output()?;
            if !out.status.success() {
                let detail = crate::safe_text(&String::from_utf8_lossy(&out.stderr))
                    .chars()
                    .take(2000)
                    .collect::<String>();
                bail!(
                    "Unable to inspect installed toolchain {}: {detail}",
                    exe.display()
                );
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
        let node = executable("node")?;
        let exe = npm_executable(&node)?;
        let output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.path().join("install.log"))?;
        let mut cmd = npm_command(&node, &exe);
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
