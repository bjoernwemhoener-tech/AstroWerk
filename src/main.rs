#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
type Raster = image::ImageBuffer<image::Rgb<u16>, Vec<u16>>;
mod edit;
mod files;
mod process;
mod ui;
fn main() -> anyhow::Result<()> {
    if std::env::args_os().len() >= 3 {
        return convert();
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1230., 800.])
            .with_min_inner_size([930., 610.])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "AstroWerk",
        options,
        Box::new(|cc| Ok(Box::new(ui::Studio::new(&cc.egui_ctx)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn convert() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("astrowerk INPUT OUTPUT [planet|moon]"))?;
    let output = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("Ausgabepfad fehlt"))?;
    anyhow::ensure!(
        !std::path::Path::new(&output).exists(),
        "Zieldatei existiert bereits"
    );
    let filter = match args.next().and_then(|v| v.into_string().ok()).as_deref() {
        Some("planet") => process::Filters::planet(),
        Some("moon") => process::Filters::moon(),
        None => process::Filters::default(),
        _ => anyhow::bail!("Unbekanntes Profil"),
    };
    let data = files::open(input.as_ref())?;
    files::save(output.as_ref(), &process::render(&data, &filter))
}
