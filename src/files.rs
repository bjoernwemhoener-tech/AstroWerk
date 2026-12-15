use crate::Raster;
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
};

pub const TYPES: &[&str] = &["fits", "fit", "fts", "tif", "tiff", "png", "jpg", "jpeg"];
fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn check(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w <= 65536 && h <= 65536 && u64::from(w) * u64::from(h) <= 48_000_000,
        "Ungültige Bildgröße. Maximal 48 Megapixel."
    );
    Ok(())
}
pub fn open(path: &Path) -> Result<Raster> {
    if matches!(ext(path).as_str(), "fits" | "fit" | "fts") {
        return read_fits(BufReader::new(File::open(path)?));
    }
    let mut dec = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = dec.dimensions();
    check(w, h)?;
    let rotation = dec.orientation()?;
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(rotation);
    Ok(img.into_rgb16())
}
pub fn save(path: &Path, img: &Raster) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    {
        let mut out = BufWriter::new(temp.as_file_mut());
        match ext(path).as_str() {
            "fit" | "fits" | "fts" => write_fits(&mut out, img)?,
            "tiff" | "tif" => img.write_to(&mut out, ImageFormat::Tiff)?,
            "png" => img.write_to(&mut out, ImageFormat::Png)?,
            "jpeg" | "jpg" => {
                let bytes: Vec<_> = img
                    .iter()
                    .map(|&v| ((v as u32 + 128) / 257) as u8)
                    .collect();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 97).encode(
                    &bytes,
                    img.width(),
                    img.height(),
                    image::ExtendedColorType::Rgb8,
                )?;
            }
            _ => bail!("Bitte .tif, .png, .fits oder .jpg als Endung verwenden."),
        }
        out.flush()?;
    }
    temp.persist(path)?;
    Ok(())
}

fn read_fits(mut input: impl Read) -> Result<Raster> {
    let mut fields = HashMap::new();
    let mut block = [0; 2880];
    'header: for i in 0.. {
        ensure!(i < 2800, "FITS-Header zu lang");
        input.read_exact(&mut block)?;
        for card in block.as_chunks::<80>().0 {
            ensure!(card.is_ascii(), "Ungültiger FITS-Header");
            let s = std::str::from_utf8(card)?;
            let key = s[..8].trim();
            if key == "END" {
                break 'header;
            }
            if card[8] == b'=' {
                fields.insert(
                    key.to_owned(),
                    s[10..].split('/').next().unwrap_or("").trim().to_owned(),
                );
            }
        }
    }
    let field = |k: &str| {
        fields
            .get(k)
            .map(String::as_str)
            .context("FITS-Header unvollständig")
    };
    ensure!(field("SIMPLE")? == "T", "Kein primäres FITS-Bild");
    let channels = match field("NAXIS")? {
        "2" => 1,
        "3" => field("NAXIS3")?.parse::<usize>()?,
        _ => 0,
    };
    ensure!(
        matches!(channels, 1 | 3),
        "Nur Mono- und RGB-FITS werden unterstützt"
    );
    let w = field("NAXIS1")?.parse::<u32>()?;
    let h = field("NAXIS2")?.parse::<u32>()?;
    check(w, h)?;
    let bits = field("BITPIX")?.parse::<i32>()?;
    ensure!(
        matches!(bits, 8 | 16 | 32 | -32 | -64),
        "Unbekanntes BITPIX"
    );
    let number =
        |k: &str, default: &str| field(k).unwrap_or(default).replace('D', "E").parse::<f64>();
    let (scale, zero, blank) = (
        number("BSCALE", "1")?,
        number("BZERO", "0")?,
        number("BLANK", "NaN")?,
    );
    let len = bits.unsigned_abs() as usize / 8;
    let n = (w * h) as usize;
    let size = n * channels * len;
    let mut buf = Vec::new();
    input.take(size as u64).read_to_end(&mut buf)?;
    ensure!(buf.len() == size, "FITS-Bild ist unvollständig");
    let value = |b: &[u8]| {
        let raw = match bits {
            8 => b[0] as f64,
            16 => i16::from_be_bytes(b.try_into().unwrap()) as f64,
            32 => i32::from_be_bytes(b.try_into().unwrap()) as f64,
            -32 => f32::from_be_bytes(b.try_into().unwrap()) as f64,
            _ => f64::from_be_bytes(b.try_into().unwrap()),
        };
        if bits > 0 && raw == blank {
            f64::NAN
        } else {
            raw * scale + zero
        }
    };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in buf.chunks_exact(len).map(value).filter(|v| v.is_finite()) {
        lo = lo.min(v);
        hi = hi.max(v)
    }
    ensure!(lo.is_finite(), "Keine gültigen FITS-Pixel");
    if lo >= 0.0 {
        if bits == 8 && hi <= 255.0 {
            lo = 0.;
            hi = 255.
        } else if bits > 0 && hi <= 65535. {
            lo = 0.;
            hi = 65535.
        } else if bits < 0 && hi <= 1. {
            lo = 0.;
            hi = 1.
        }
    }
    let span = if hi > lo { hi - lo } else { 1. };
    ensure!(span.is_finite(), "Ungültiger FITS-Wertebereich");
    Ok(Raster::from_fn(w, h, |x, y| {
        let i = ((h - y - 1) * w + x) as usize;
        image::Rgb(std::array::from_fn(|c| {
            let p = ((c % channels) * n + i) * len;
            let v = value(&buf[p..p + len]);
            if v.is_finite() {
                ((v - lo) / span * 65535.).round() as u16
            } else {
                0
            }
        }))
    }))
}
fn write_fits(mut out: impl Write, img: &Raster) -> Result<()> {
    let (w, h) = img.dimensions();
    let mut header = String::new();
    for (name, v) in [
        ("SIMPLE", "T"),
        ("BITPIX", "16"),
        ("NAXIS", "3"),
        ("NAXIS1", &w.to_string()),
        ("NAXIS2", &h.to_string()),
        ("NAXIS3", "3"),
        ("BSCALE", "1"),
        ("BZERO", "32768"),
    ] {
        header.push_str(&format!("{name:<8}= {v:>20}{:50}", ""));
    }
    header.push_str("END");
    write!(out, "{header:<2880}")?;
    for c in 0..3 {
        for y in (0..h).rev() {
            for x in 0..w {
                out.write_all(&(img.get_pixel(x, y)[c] ^ 0x8000).to_be_bytes())?;
            }
        }
    }
    out.write_all(&vec![0; ((2880 - w * h * 6 % 2880) % 2880) as usize])?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let r = Raster::from_fn(256, 256, |x, y| {
            let v = (x + 256 * y) as u16;
            image::Rgb([v, !v, v.rotate_left(5)])
        });
        for e in ["fits", "tif", "png"] {
            let path = dir.path().join(format!("test.{e}"));
            save(&path, &r).unwrap();
            assert_eq!(open(&path).unwrap(), r);
        }
        let mut bytes = Vec::new();
        write_fits(&mut bytes, &r).unwrap();
        assert_eq!(bytes.len() % 2880, 0);
        assert!(read_fits(&bytes[..3000]).is_err());
    }
}
