use std::fmt::Write as _;
use std::io::Cursor;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use imgalifier::{ColorType, Encode, Image};

struct Plain<'a> {
    width: u32,
    height: u32,
    channels: usize,
    data: &'a [u8],
}

fn plain(image: &Image) -> Option<Plain<'_>> {
    let channels = match image.color() {
        ColorType::Gray => 1,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        ColorType::GrayAlpha => return None,
    };
    if image.bits() != 8 {
        return None;
    }
    Some(Plain {
        width: image.width(),
        height: image.height(),
        channels,
        data: image.as_u8()?,
    })
}

type Encoder = fn(&Image, &Plain<'_>) -> Result<Vec<u8>>;

struct Entry {
    format: &'static str,
    name: &'static str,
    encode: Encoder,
}

fn imgalifier_png(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::Png, 1)?)
}

fn imgalifier_tiff(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::Tiff, 1)?)
}

fn imgalifier_webp(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::Webp, 1)?)
}

fn imgalifier_jxl(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::Jxl, 1)?)
}

fn imgalifier_qoi(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::Qoi, 1)?)
}

fn imgalifier_jpegls(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::JpegLs, 1)?)
}

fn imgalifier_j2k(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::JPEG2000_DEFAULT, 1)?)
}

fn imgalifier_htj2k(image: &Image, _: &Plain<'_>) -> Result<Vec<u8>> {
    Ok(image.encode_threaded(Encode::HTJ2K_DEFAULT, 1)?)
}

fn png_crate(p: &Plain<'_>, compression: png::Compression) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, p.width, p.height);
    encoder.set_color(match p.channels {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(p.data)?;
    writer.finish()?;
    Ok(out)
}

fn png_crate_fast(_: &Image, p: &Plain<'_>) -> Result<Vec<u8>> {
    png_crate(p, png::Compression::Fast)
}

fn png_crate_high(_: &Image, p: &Plain<'_>) -> Result<Vec<u8>> {
    png_crate(p, png::Compression::High)
}

fn tiff_crate(_: &Image, p: &Plain<'_>) -> Result<Vec<u8>> {
    use tiff::encoder::{TiffEncoder, colortype, compression::Deflate};
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut encoder = TiffEncoder::new(&mut cursor)?;
        match p.channels {
            1 => encoder.write_image_with_compression::<colortype::Gray8, _>(p.width, p.height, Deflate::default(), p.data)?,
            3 => encoder.write_image_with_compression::<colortype::RGB8, _>(p.width, p.height, Deflate::default(), p.data)?,
            _ => encoder.write_image_with_compression::<colortype::RGBA8, _>(p.width, p.height, Deflate::default(), p.data)?,
        }
    }
    Ok(cursor.into_inner())
}

fn image_webp_crate(_: &Image, p: &Plain<'_>) -> Result<Vec<u8>> {
    let color = match p.channels {
        1 => image_webp::ColorType::L8,
        3 => image_webp::ColorType::Rgb8,
        _ => image_webp::ColorType::Rgba8,
    };
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out).encode(p.data, p.width, p.height, color)?;
    Ok(out)
}

fn jxl_encoder_crate(_: &Image, p: &Plain<'_>) -> Result<Vec<u8>> {
    use jxl_encoder::{LosslessConfig, PixelLayout};
    let layout = match p.channels {
        1 => PixelLayout::Gray8,
        3 => PixelLayout::Rgb8,
        _ => bail!("jxl-encoder: RGBA not benchmarked"),
    };
    LosslessConfig::new()
        .with_effort(3)
        .with_threads(1)
        .encode(p.data, p.width as usize, p.height as usize, layout)
        .map_err(|e| anyhow!("jxl-encoder: {e:?}"))
}

fn entries() -> Vec<Entry> {
    let e = |format, name, encode| Entry { format, name, encode };
    vec![
        e("PNG", "imgalifier", imgalifier_png),
        e("PNG", "png crate (Fast)", png_crate_fast),
        e("PNG", "png crate (High)", png_crate_high),
        e("TIFF Deflate", "imgalifier", imgalifier_tiff),
        e("TIFF Deflate", "tiff crate", tiff_crate),
        e("WebP lossless", "imgalifier", imgalifier_webp),
        e("WebP lossless", "image-webp", image_webp_crate),
        e("JPEG XL lossless", "imgalifier", imgalifier_jxl),
        e("JPEG XL lossless", "jxl-encoder (effort 3)", jxl_encoder_crate),
        e("QOI", "imgalifier", imgalifier_qoi),
        e("JPEG-LS", "imgalifier", imgalifier_jpegls),
        e("JPEG 2000 lossless", "imgalifier", imgalifier_j2k),
        e("HTJ2K lossless", "imgalifier", imgalifier_htj2k),
    ]
}

fn best_of<T>(runs: usize, mut f: impl FnMut() -> Result<T>) -> Result<(T, f64)> {
    let mut best = f64::INFINITY;
    let mut last = None;
    for _ in 0..runs.max(1) {
        let start = Instant::now();
        let value = f()?;
        best = best.min(start.elapsed().as_secs_f64());
        last = Some(value);
    }
    Ok((last.context("no run")?, best))
}

/// Number of differing samples after decoding with imgalifier; `None` when the shape does not match.
fn decoded_diff(bytes: &[u8], p: &Plain<'_>) -> Result<Option<usize>> {
    let decoded = imgalifier::decode(bytes)?;
    if decoded.width() != p.width || decoded.height() != p.height || decoded.bits() != 8 {
        return Ok(None);
    }
    let Some(data) = decoded.as_u8() else { return Ok(None) };
    if data.len() != p.data.len() {
        return Ok(None);
    }
    Ok(Some(data.iter().zip(p.data).filter(|(a, b)| a != b).count()))
}

/// Markdown table: output size, encode time and whether imgalifier decodes the result to the same samples.
pub fn bench(sources: &[(String, Image)], runs: usize) -> Result<String> {
    let mut table = String::from(
        "| image | size | format | encoder | bytes | ratio | time ms | imgalifier decodes it |\n|---|---|---|---|---|---|---|---|\n",
    );
    let mut rows = 0;
    let entries = entries();
    for (id, image) in sources {
        let Some(p) = plain(image) else { continue };
        for entry in &entries {
            let (bytes, seconds) = match best_of(runs, || (entry.encode)(image, &p)) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{id} {} {}: {e:#}", entry.format, entry.name);
                    continue;
                }
            };
            let check = match decoded_diff(&bytes, &p) {
                Ok(Some(0)) => "bit-exact".to_owned(),
                Ok(Some(n)) => format!("diff{n}"),
                Ok(None) => "shape differs".to_owned(),
                Err(e) => format!("error: {e}"),
            };
            writeln!(
                table,
                "| {id} | {}x{}x{} | {} | {} | {} | {:.3} | {:.2} | {check} |",
                p.width,
                p.height,
                p.channels,
                entry.format,
                entry.name,
                bytes.len(),
                bytes.len() as f64 / p.data.len().max(1) as f64,
                seconds * 1000.0
            )?;
            rows += 1;
        }
    }
    if rows == 0 {
        bail!("no 8-bit gray, RGB or RGBA inputs in the manifest");
    }
    Ok(table)
}
