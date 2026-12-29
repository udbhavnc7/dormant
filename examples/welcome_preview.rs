//! Export actual terminal cells, not a separate design mockup.
fn main() -> anyhow::Result<()> {
    let destination = std::env::args().nth(1).unwrap_or_else(|| "previews".into());
    std::fs::create_dir_all(&destination)?;
    for screen in ["splash", "dashboard", "actions"] {
        std::fs::write(
            std::path::Path::new(&destination).join(format!("{screen}.svg")),
            dormant::ui::export_welcome_svg(screen)?,
        )?;
    }
    Ok(())
}
