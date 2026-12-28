//! Explicitly consented public-registry integration test. Every path is disposable.
#[cfg(target_os = "linux")]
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
        let status = Command::new("npm")
            .args(args)
            .current_dir(&root)
            .env_clear()
            .env(
                "PATH",
                std::env::var_os("PATH").context("PATH unavailable")?,
            )
            .env("HOME", &home)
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
    lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "sleep")?)?;
    lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "wake")?)?;
    assert_eq!(before, scan::fingerprint(&root)?);
    let asleep = lifecycle::execute(&store, &lifecycle::review(&store, &project.id, "sleep")?)?;
    npm::rehearse(&store, &project.id, &asleep.snapshot)?;
    let _review = npm::reclaim_review(&store, &project.id)?;
    let reclaimed = npm::reclaim(&store, &project.id, &asleep.snapshot)?;
    assert_eq!(reclaimed.state, "regenerable");
    npm::regenerate(&store, &project.id, &asleep.snapshot)?;
    assert_eq!(before, scan::fingerprint(&root)?);
    assert!(!root.join("SCRIPT_RAN").exists());
    println!(
        "Public npm fixture: sleep/wake and rehearse/reclaim/regenerate matched complete original fingerprints. Lifecycle scripts never ran."
    );
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    println!("Public npm mutation fixture is Linux-only; other platforms retain inspection.");
}
