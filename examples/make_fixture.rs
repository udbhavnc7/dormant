use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn main() -> io::Result<()> {
    let base = std::env::var_os("DORMANT_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&base)?;
    let root = base.join(format!(
        "dormant-fixture-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join("node_modules/tiny-demo"))?;
    fs::write(
        root.join("package.json"),
        r#"{"name":"dormant-demo","version":"1.0.0","private":true,"dependencies":{"tiny-demo":"1.0.0"}}"#,
    )?;
    fs::write(
        root.join("package-lock.json"),
        r#"{"name":"dormant-demo","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"dormant-demo","version":"1.0.0","dependencies":{"tiny-demo":"1.0.0"}},"node_modules/tiny-demo":{"version":"1.0.0"}}}"#,
    )?;
    fs::write(
        root.join("node_modules/tiny-demo/package.json"),
        r#"{"name":"tiny-demo","version":"1.0.0","main":"index.js"}"#,
    )?;
    fs::write(
        root.join("node_modules/tiny-demo/index.js"),
        "module.exports = 'hello, dormant';\n",
    )?;
    fs::write(
        root.join("index.js"),
        "console.log(require('tiny-demo'));\n",
    )?;
    fs::write(root.join(".gitignore"), "node_modules/\n.env\n")?;
    fs::write(
        root.join(".env"),
        "DEMO_SECRET=fixture-only-not-a-real-secret\n",
    )?;
    fs::write(
        root.join("DORMANT-FIXTURE.txt"),
        "Disposable local test data. The dependency is synthetic; npm ci is not expected to restore it. No installation or network was used.\n",
    )?;
    println!("{}", root.display());
    Ok(())
}
