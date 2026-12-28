//! Explicitly consented public-registry integration test. Every path is disposable.
#[cfg(any(target_os = "linux", windows))]
fn main() -> anyhow::Result<()> {
    use anyhow::{Context, bail};
    use dormant::{lifecycle, npm, scan, store::Store};
    use std::{
        fs,
        process::{Command, Stdio},
    };
    if !std::env::args().any(|arg| arg == "--allow-network") {
        bail!(
            "This test installs is-number@7.0.0 from the public npm registry into temporary fixtures. Pass --allow-network explicitly."
        );
    }
    let temporary = tempfile::tempdir()?;
    let root = temporary.path().join("public-npm-fixture");
    let home = temporary.path().join("state");
    fs::create_dir(&root)?;
    let store = Store::at(home.clone())?;
    let user = tempfile::NamedTempFile::new_in(&home)?;
    let global = tempfile::NamedTempFile::new_in(&home)?;
    fs::write(
        root.join("package.json"),
        r#"{"name":"dormant-public-fixture","version":"1.0.0","private":true,"dependencies":{"is-number":"7.0.0"},"scripts":{"postinstall":"node -e \"require('fs').writeFileSync('SCRIPT_RAN','bad')\""}}"#,
    )?;
    fs::write(root.join("source.js"), "// preserved source\n")?;
    fs::write(root.join(".env"), "FIXTURE_SECRET=not-real\n")?;
    for args in [
        vec![
            "install",
            "--package-lock-only",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
        ],
        vec!["ci", "--ignore-scripts", "--no-audit", "--no-fund"],
    ] {
        let output = fs::File::create(home.join("initial-install.log"))?;
        #[cfg(windows)]
        let mut command = {
            let node = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .map(|p| p.join("node.exe"))
                .find(|p| p.is_file())
                .context("node.exe unavailable")?;
            let npm = node
                .parent()
                .context("Node parent")?
                .join("node_modules/npm/bin/npm-cli.js");
            let mut cmd = Command::new(node);
            cmd.arg(npm);
            cmd
        };
        #[cfg(not(windows))]
        let mut command = Command::new("npm");
        let system = std::env::var_os("SystemRoot").unwrap_or_default();
        let temp = home.join("temp");
        fs::create_dir_all(&temp)?;
        let status = command
            .args(args)
            .current_dir(&root)
            .env_clear()
            .env(
                "PATH",
                std::env::var_os("PATH").context("PATH unavailable")?,
            )
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("SystemRoot", system)
            .env("TEMP", &temp)
            .env("TMP", &temp)
            .env("NPM_CONFIG_USERCONFIG", user.path())
            .env("NPM_CONFIG_GLOBALCONFIG", global.path())
            .env("NPM_CONFIG_CACHE", home.join("initial-cache"))
            .env("NPM_CONFIG_REGISTRY", "https://registry.npmjs.org/")
            .env("NPM_CONFIG_IGNORE_SCRIPTS", "true")
            .env("NPM_CONFIG_UPDATE_NOTIFIER", "false")
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output)
            .status()?;
        if !status.success() {
            bail!("Public fixture setup failed");
        }
    }
    if root.join("SCRIPT_RAN").exists() {
        bail!("A lifecycle script ran unexpectedly");
    }
    let project = store.add(&root)?;
    let before = scan::fingerprint(&root)?;
    println!("Verify direct sleep");
    lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "sleep")?)
        .context("direct sleep")?;
    println!("Verify direct wake");
    lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "wake")?)
        .context("direct wake")?;
    assert_eq!(before, scan::fingerprint(&root)?);
    let asleep = lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "sleep")?)?;
    println!("Verify restoration rehearsal");
    npm::rehearse(&store, &project.id, &asleep.snapshot).context("rehearsal")?;
    let _review = npm::reclaim_review(&store, &project.id)?;
    let reclaimed = npm::reclaim(&store, &project.id, &asleep.snapshot)?;
    assert_eq!(reclaimed.state, "regenerable");
    println!("Verify regeneration after reclaim");
    npm::regenerate(&store, &project.id, &asleep.snapshot).context("regeneration")?;
    assert_eq!(before, scan::fingerprint(&root)?);
    assert!(!root.join("SCRIPT_RAN").exists());
    println!(
        "Public npm fixture: sleep/wake and rehearse/reclaim/regenerate matched complete original fingerprints. Lifecycle scripts never ran."
    );
    Ok(())
}
#[cfg(not(any(target_os = "linux", windows)))]
fn main() {
    println!("Public npm mutation fixture is Linux-only; other platforms retain inspection.");
}
