//! Decodes every file of a manifest with every Rust decoder that can read it and prints one TSV line per
//! (file, decoder): `ok` (same pixels as imgalifier), `diff<N>` (largest 8-bit sample difference to imgalifier), `layout`
//! (other size or channel count), `ERR <message>` or `panic`. `scripts/format_matrix.py` turns it into FORMATS_MATRIX.md.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use anyhow::{Context, Result, anyhow};

pub struct Out {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

type DecodeFn = fn(&[u8]) -> Result<Out>;

pub struct Decoder {
    pub name: &'static str,
    /// Corpus folders the decoder is run on (empty: decided by `applies` alone).
    pub folders: &'static [&'static str],
    pub applies: fn(&[u8]) -> bool,
    pub decode: DecodeFn,
}

fn is_jpeg(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0xD8])
}
fn is_png(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG\r\n\x1a\n")
}
fn is_tiff(b: &[u8]) -> bool {
    b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") || b.starts_with(b"II+\0") || b.starts_with(b"MM\0+")
}
fn is_webp(b: &[u8]) -> bool {
    b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP"
}
fn is_jxl(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0x0A]) || b.starts_with(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' '])
}
fn always(_: &[u8]) -> bool {
    true
}

fn imgalifier(b: &[u8]) -> Result<Out> {
    let image = imgalifier::decode(b)?;
    let shift = image.bits().saturating_sub(8);
    let data = image.samples_u16().iter().map(|&v| (v >> shift) as u8).collect();
    Ok(Out {
        width: image.width() as usize,
        height: image.height() as usize,
        channels: image.channels(),
        data,
    })
}

fn zune_jpeg(b: &[u8]) -> Result<Out> {
    let mut d = zune_jpeg::JpegDecoder::new(Cursor::new(b));
    let data = d.decode().map_err(|e| anyhow!("{e:?}"))?;
    let (width, height) = d.dimensions().context("no dimensions")?;
    Ok(Out {
        width,
        height,
        channels: data.len() / (width * height).max(1),
        data,
    })
}

fn jpeg_decoder(b: &[u8]) -> Result<Out> {
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(b));
    let px = d.decode()?;
    let info = d.info().context("no info")?;
    let (width, height) = (usize::from(info.width), usize::from(info.height));
    let data = if info.pixel_format == jpeg_decoder::PixelFormat::L16 {
        px.chunks(2).map(|c| c[0]).collect()
    } else {
        px
    };
    Ok(Out {
        width,
        height,
        channels: data.len() / (width * height).max(1),
        data,
    })
}

fn image_crate(b: &[u8]) -> Result<Out> {
    let img = image::load_from_memory(b)?;
    let (width, height) = (img.width() as usize, img.height() as usize);
    let channels = usize::from(img.color().channel_count());
    let data = match channels {
        1 => img.to_luma8().into_raw(),
        2 => img.to_luma_alpha8().into_raw(),
        3 => img.to_rgb8().into_raw(),
        _ => img.to_rgba8().into_raw(),
    };
    Ok(Out {
        width,
        height,
        channels,
        data,
    })
}

fn png_crate(b: &[u8]) -> Result<Out> {
    let mut decoder = png::Decoder::new(Cursor::new(b));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().context("size")?];
    let info = reader.next_frame(&mut buf)?;
    buf.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    let data = if info.bit_depth == png::BitDepth::Sixteen {
        buf.chunks(2).map(|c| c[0]).collect()
    } else {
        buf
    };
    Ok(Out {
        width: info.width as usize,
        height: info.height as usize,
        channels,
        data,
    })
}

fn tiff_crate(b: &[u8]) -> Result<Out> {
    let mut d = tiff::decoder::Decoder::new(Cursor::new(b))?;
    let (w, h) = d.dimensions()?;
    let data = match d.read_image()? {
        tiff::decoder::DecodingResult::U8(v) => v,
        tiff::decoder::DecodingResult::U16(v) => v.iter().map(|&x| (x >> 8) as u8).collect(),
        other => return Err(anyhow!("sample type {:?}", std::mem::discriminant(&other))),
    };
    let (width, height) = (w as usize, h as usize);
    Ok(Out {
        width,
        height,
        channels: data.len() / (width * height).max(1),
        data,
    })
}

fn image_webp(b: &[u8]) -> Result<Out> {
    let mut d = image_webp::WebPDecoder::new(Cursor::new(b))?;
    let (w, h) = d.dimensions();
    let size = d.output_buffer_size().context("size")?;
    let mut data = vec![0; size];
    d.read_image(&mut data)?;
    let (width, height) = (w as usize, h as usize);
    Ok(Out {
        width,
        height,
        channels: size / (width * height).max(1),
        data,
    })
}

fn jxl_oxide(b: &[u8]) -> Result<Out> {
    let img = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(b))
        .map_err(|e| anyhow!("{e}"))?;
    let render = img.render_frame(0).map_err(|e| anyhow!("{e}"))?;
    let fb = render.image_all_channels();
    let (width, height, channels) = (fb.width(), fb.height(), fb.channels());
    let data = fb
        .buf()
        .iter()
        .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    Ok(Out {
        width,
        height,
        channels,
        data,
    })
}

fn interleave_planes(planes: &[Vec<u8>], width: usize, height: usize) -> Out {
    let channels = planes.len();
    let mut data = vec![0; width * height * channels];
    for (c, plane) in planes.iter().enumerate() {
        for (i, &v) in plane.iter().enumerate().take(width * height) {
            data[i * channels + c] = v;
        }
    }
    Out {
        width,
        height,
        channels,
        data,
    }
}

fn codecsls(b: &[u8]) -> Result<Out> {
    let d = codecsls::jpegls::Decoder::new(b).map_err(|e| anyhow!("{e}"))?;
    let f = d.frame();
    let bytes = d.decode().map_err(|e| anyhow!("{e}"))?;
    let data = if f.bits_per_sample > 8 {
        bytes.chunks(2).map(|c| c[1]).collect()
    } else {
        bytes
    };
    Ok(Out {
        width: f.width as usize,
        height: f.height as usize,
        channels: usize::from(f.components),
        data,
    })
}

fn dcmnorm_jpegls(b: &[u8]) -> Result<Out> {
    let (bytes, info) =
        dcmnorm_jpegls::decode_to_interleaved_bytes_with_options(b, &Default::default()).map_err(|e| anyhow!("{e}"))?;
    let (width, height) = (info.width as usize, info.height as usize);
    Ok(Out {
        width,
        height,
        channels: bytes.len() / (width * height).max(1),
        data: bytes,
    })
}

fn openjp2(b: &[u8]) -> Result<Out> {
    let image = openjp2::Image::from_bytes_with(b, openjp2::DecodeParameters::new()).map_err(|e| anyhow!("{e}"))?;
    let comps = image.components();
    let first = comps.first().context("no components")?;
    let (width, height) = (first.w as usize, first.h as usize);
    let planes = comps
        .iter()
        .map(|c| {
            let shift = c.prec.saturating_sub(8);
            let add = if c.sgnd != 0 { 1 << (c.prec - 1) } else { 0 };
            c.data()
                .context("no samples")
                .map(|d| d.iter().map(|&v| ((v + add) >> shift).clamp(0, 255) as u8).collect())
        })
        .collect::<Result<Vec<Vec<u8>>>>()?;
    Ok(interleave_planes(&planes, width, height))
}

fn hayro_jpeg2000(b: &[u8]) -> Result<Out> {
    let image =
        hayro_jpeg2000::Image::new(b, &hayro_jpeg2000::DecodeSettings::default()).map_err(|e| anyhow!("{e:?}"))?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut ctx = hayro_jpeg2000::DecoderContext::default();
    let decoded = image.decode(&mut ctx).map_err(|e| anyhow!("{e:?}"))?;
    let planes: Vec<Vec<u8>> = decoded
        .components()
        .iter()
        .map(|c| c.samples().iter().map(|&v| v.round().clamp(0.0, 255.0) as u8).collect())
        .collect();
    Ok(interleave_planes(&planes, width, height))
}

pub fn decoders() -> Vec<Decoder> {
    let d = |name, folders, applies, decode| Decoder {
        name,
        folders,
        applies,
        decode,
    };
    vec![
        d("imgalifier", &[], always, imgalifier),
        d("zune-jpeg", &[], is_jpeg, zune_jpeg),
        d("jpeg-decoder", &[], is_jpeg, jpeg_decoder),
        d("image (jpeg)", &["jpeg"], is_jpeg, image_crate),
        d("png", &[], is_png, png_crate),
        d("image (png)", &["png"], is_png, image_crate),
        d("tiff", &[], is_tiff, tiff_crate),
        d("image (tiff)", &["tiff"], is_tiff, image_crate),
        d("image-webp", &[], is_webp, image_webp),
        d("image (webp)", &["webp"], is_webp, image_crate),
        d("jxl-oxide", &[], is_jxl, jxl_oxide),
        d("codecsls", &["jpeg-ls"], always, codecsls),
        d("dcmnorm-jpegls", &["jpeg-ls"], always, dcmnorm_jpegls),
        d("openjp2", &["jpeg2000"], always, openjp2),
        d("hayro-jpeg2000", &["jpeg2000"], always, hayro_jpeg2000),
        d("image (bmp)", &["bmp"], always, image_crate),
        d("image (gif)", &["gif"], always, image_crate),
        d("image (ico)", &["ico"], always, image_crate),
        d("image (tga)", &["tga"], always, image_crate),
        d("image (pnm)", &["pnm"], always, image_crate),
        d("image (qoi)", &["qoi"], always, image_crate),
        d("image (hdr)", &["hdr"], always, image_crate),
        d("image (exr)", &["exr"], always, image_crate),
        d("image (dds)", &["dds"], always, image_crate),
        d("image (farbfeld)", &["farbfeld"], always, image_crate),
    ]
}

fn compare(reference: &Out, other: &Out) -> String {
    if (reference.width, reference.height, reference.channels) != (other.width, other.height, other.channels)
        || reference.data.len() != other.data.len()
    {
        return format!("layout {}x{}x{}", other.width, other.height, other.channels);
    }
    let max = reference
        .data
        .iter()
        .zip(&other.data)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    if max == 0 { "ok".into() } else { format!("diff{max}") }
}

fn run(decoder: &Decoder, bytes: &[u8]) -> std::result::Result<Out, String> {
    match catch_unwind(AssertUnwindSafe(|| (decoder.decode)(bytes))) {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(e)) => Err(format!(
            "ERR {}",
            e.to_string()
                .replace(['\t', '\n'], " ")
                .chars()
                .take(80)
                .collect::<String>()
        )),
        Err(_) => Err("panic".into()),
    }
}

pub fn matrix(manifest: &Path, base: &Path) -> Result<String> {
    let decoders = decoders();
    let mut out = String::from("path\tdecoder\tresult\n");
    for (_, rel) in crate::corpus::read_manifest(manifest)? {
        let path = rel;
        let bytes = std::fs::read(&path).with_context(|| path.display().to_string())?;
        let name = path.strip_prefix(base).unwrap_or(&path).display().to_string();
        let reference = run(&decoders[0], &bytes);
        let folder = name.split('/').next().unwrap_or("");
        let applicable = |d: &&Decoder| {
            d.name == "imgalifier" || ((d.folders.is_empty() || d.folders.contains(&folder)) && (d.applies)(&bytes))
        };
        for d in decoders.iter().filter(applicable) {
            let result = match (&run(d, &bytes), &reference) {
                (Err(e), _) => e.clone(),
                (Ok(_), Err(_)) if d.name != "imgalifier" => "decoded (imgalifier failed)".into(),
                (Ok(_), _) if d.name == "imgalifier" => "ok".into(),
                (Ok(o), Ok(r)) => compare(r, o),
                (Ok(_), Err(_)) => unreachable!(),
            };
            out.push_str(&format!("{name}\t{}\t{result}\n", d.name));
        }
    }
    Ok(out)
}
