#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    use dormant::{
        lifecycle,
        store::{Appearance, Store},
        ui,
    };
    use std::fs;
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("travel-demo");
    fs::create_dir_all(root.join("node_modules/demo"))?;
    fs::write(
        root.join("package.json"),
        r#"{"name":"demo","version":"1"}"#,
    )?;
    fs::write(
        root.join("package-lock.json"),
        r#"{"name":"demo","version":"1","lockfileVersion":3}"#,
    )?;
    fs::write(
        root.join("node_modules/demo/index.js"),
        "module.exports = 'fixture';\n",
    )?;
    let store = Store::at(fixture.path().join("state"))?;
    let p = store.add(&root)?;
    let plan = lifecycle::review(&store, &p.id, "sleep")?;
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "review.svg".into());
    fs::write(out, ui::export_review_svg(&plan, &Appearance::default())?)?;
    println!("Rendered a read-only fixture review; no sleep operation committed.");
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    println!("The real lifecycle review snapshot fixture requires Linux.");
}
