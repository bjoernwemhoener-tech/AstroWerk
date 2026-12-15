type Raster = image::ImageBuffer<image::Rgb<u16>, Vec<u16>>;
mod files;
mod process;
fn main() -> anyhow::Result<()> {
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
