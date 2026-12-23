use std::path::{Path, PathBuf};

use dicom_pixeldata::{PhotometricInterpretation, PixelDecoder, PlanarConfiguration};

use crate::{
    error::{BenchError, Result, bail, ensure},
    image::{Image, Photometric, Shape},
};

pub struct Sample {
    pub id: String,
    pub category: String,
    pub image: Image,
}

/// `category<TAB>path` per line; `#` starts a comment. Relative paths start at the manifest's directory.
pub fn read_manifest(path: &Path) -> Result<Vec<(String, PathBuf)>> {
    let text = std::fs::read_to_string(path).map_err(BenchError::file(path))?;
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (category, file) = l
                .split_once('\t')
                .ok_or_else(|| BenchError::Invalid(format!("no TAB in manifest line {l:?}")))?;
            let file = PathBuf::from(file);
            Ok((
                category.to_owned(),
                if file.is_relative() { base.join(file) } else { file },
            ))
        })
        .collect()
}

pub fn load(category: &str, path: &Path, frames_per_file: usize) -> Result<Vec<Sample>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
    let short = stem
        .char_indices()
        .rev()
        .nth(23)
        .and_then(|(at, _)| stem.get(at..))
        .unwrap_or(stem);
    let images = match ext.as_str() {
        "dcm" => load_dicom(path, frames_per_file)?,
        "pgm" => vec![(0, load_pgm(path)?)],
        "raw" => vec![(0, load_raw(path)?)],
        "jpg" | "jpeg" if is_lossless_jpeg(path)? => vec![(0, load_lossless_jpeg(path)?)],
        _ => vec![(0, load_picture(path)?)],
    };
    Ok(images
        .into_iter()
        .map(|(frame, image)| Sample {
            id: format!("{category}/{short}#{frame}"),
            category: category.to_owned(),
            image,
        })
        .collect())
}

fn load_dicom(path: &Path, frames_per_file: usize) -> Result<Vec<(usize, Image)>> {
    let obj = dicom_object::open_file(path).map_err(|e| BenchError::Context {
        what: path.display().to_string(),
        source: Box::new(e.into()),
    })?;
    let decoded = obj.decode_pixel_data().map_err(|e| BenchError::Context {
        what: format!("decode {}", path.display()),
        source: Box::new(e.into()),
    })?;
    let (rows, cols) = (decoded.rows(), decoded.columns());
    let spp = decoded.samples_per_pixel();
    let frames = decoded.number_of_frames() as usize;
    let bits = decoded.bits_stored();
    let allocated = decoded.bits_allocated();
    let photometric = match (spp, decoded.photometric_interpretation()) {
        (1, PhotometricInterpretation::Monochrome2 | PhotometricInterpretation::Monochrome1) => Photometric::Monochrome,
        (3, PhotometricInterpretation::Rgb) => Photometric::Rgb,
        (spp, p) => bail!("unsupported spp {spp} / {p:?}"),
    };
    ensure!(matches!(allocated, 8 | 16), "bits allocated {allocated}");
    let shape = Shape {
        width: u16::try_from(cols)?,
        height: u16::try_from(rows)?,
        bits: bits as u8,
        photometric,
    };
    let frame_bytes = shape.samples() * usize::from(allocated / 8);
    let data = decoded.data();
    ensure!(
        data.len() >= frame_bytes * frames,
        "pixel data {} < {}",
        data.len(),
        frame_bytes * frames
    );
    let planar = spp == 3 && decoded.planar_configuration() == PlanarConfiguration::PixelFirst;
    let picks = pick_frames(frames, frames_per_file);
    picks
        .into_iter()
        .map(|f| {
            let raw = &data[f * frame_bytes..(f + 1) * frame_bytes];
            let samples: Vec<u16> = if allocated == 8 {
                raw.iter().map(|&b| u16::from(b)).collect()
            } else {
                raw.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&p| u16::from_ne_bytes(p) & shape.max_value())
                    .collect()
            };
            let image = if planar {
                let planes: Vec<Vec<u16>> = samples.chunks_exact(shape.pixels()).map(<[u16]>::to_vec).collect();
                Image::from_planes(shape, &planes)?
            } else {
                Image::new(shape, samples)?
            };
            Ok((f, image))
        })
        .collect()
}

fn pick_frames(frames: usize, wanted: usize) -> Vec<usize> {
    if frames <= wanted {
        return (0..frames).collect();
    }
    (0..wanted)
        .map(|k| k * frames / wanted + frames / (2 * wanted))
        .collect()
}

fn load_picture(path: &Path) -> Result<Image> {
    let img = image::open(path).map_err(|e| BenchError::Context {
        what: path.display().to_string(),
        source: Box::new(e.into()),
    })?;
    let (w, h) = (u16::try_from(img.width())?, u16::try_from(img.height())?);
    match img {
        image::DynamicImage::ImageLuma8(g) => Image::new(
            Shape {
                width: w,
                height: h,
                bits: 8,
                photometric: Photometric::Monochrome,
            },
            g.into_raw().into_iter().map(u16::from).collect(),
        ),
        image::DynamicImage::ImageLuma16(g) => {
            let raw = g.into_raw();
            let bits = (16 - raw.iter().copied().max().unwrap_or(1).leading_zeros()).max(2) as u8;
            Image::new(
                Shape {
                    width: w,
                    height: h,
                    bits,
                    photometric: Photometric::Monochrome,
                },
                raw,
            )
        }
        other => Image::new(
            Shape {
                width: w,
                height: h,
                bits: 8,
                photometric: Photometric::Rgb,
            },
            other.to_rgb8().into_raw().into_iter().map(u16::from).collect(),
        ),
    }
}

fn is_lossless_jpeg(path: &Path) -> Result<bool> {
    let data = std::fs::read(path)?;
    Ok(data.windows(2).take(4096).any(|w| w == [0xFF, 0xC3]))
}

/// Lossless JPEG (SOF3) frames; Bits Stored is the largest sample's bit count rounded up to even (sensors
/// are 10/12/14-bit), since writers often put P = 16 for data of fewer bits.
fn load_lossless_jpeg(path: &Path) -> Result<Image> {
    let decoded = imagia::decode(&std::fs::read(path)?)?;
    let image = Image::from_imagia(&decoded)?;
    let max = image.samples.iter().copied().max().unwrap_or(1);
    let bits = ((16 - max.leading_zeros()).max(2) as u8)
        .next_multiple_of(2)
        .max(if decoded.bits() <= 8 { 8 } else { 2 });
    if bits < image.shape.bits {
        eprintln!(
            "{}: lossless JPEG P={}, samples fit in {bits} bits",
            path.display(),
            image.shape.bits
        );
    }
    Image::new(
        Shape {
            bits: bits.min(image.shape.bits),
            ..image.shape
        },
        image.samples,
    )
}

fn load_pgm(path: &Path) -> Result<Image> {
    let data = std::fs::read(path)?;
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while at < data.len() && data[at].is_ascii_whitespace() {
            at += 1;
        }
        if data.get(at) == Some(&b'#') {
            while at < data.len() && data[at] != b'\n' {
                at += 1;
            }
            continue;
        }
        let start = at;
        while at < data.len() && !data[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(std::str::from_utf8(&data[start..at])?.to_owned());
    }
    ensure!(fields[0] == "P5", "only binary PGM (P5)");
    let (w, h, max): (u16, u16, u32) = (fields[1].parse()?, fields[2].parse()?, fields[3].parse()?);
    let bits = (32 - max.leading_zeros()) as u8;
    let body = &data[at + 1..];
    let shape = Shape {
        width: w,
        height: h,
        bits,
        photometric: Photometric::Monochrome,
    };
    let samples = if max < 256 {
        body.iter().take(shape.pixels()).map(|&b| u16::from(b)).collect()
    } else {
        body.as_chunks::<2>()
            .0
            .iter()
            .take(shape.pixels())
            .map(|&p| u16::from_be_bytes(p))
            .collect()
    };
    Image::new(shape, samples)
}

/// `<anything>_<W>x<H>_<bits>bit.raw`, little-endian u16 samples.
fn load_raw(path: &Path) -> Result<Image> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(BenchError::Missing("name"))?;
    let parts: Vec<&str> = stem.rsplitn(3, '_').collect();
    ensure!(parts.len() == 3, "raw name must end with _<W>x<H>_<bits>bit");
    let bits: u8 = parts[0].trim_end_matches("bit").parse()?;
    let (w, h) = parts[1].split_once('x').ok_or(BenchError::Missing("WxH"))?;
    let shape = Shape {
        width: w.parse()?,
        height: h.parse()?,
        bits,
        photometric: Photometric::Monochrome,
    };
    Image::from_bytes(shape, &std::fs::read(path)?)
}

/// 12-bit test image from a real 8-bit one: value x16 plus deterministic noise of about 2 LSB, the
/// low-bit noise of a sensor. Only for exercising 12-bit code paths; sizes are not representative.
pub fn synthetic_12bit(source: &Sample) -> Option<Sample> {
    let s = source.image.shape;
    if s.bits != 8 || s.photometric != Photometric::Monochrome {
        return None;
    }
    let mut state = 0x9E37_79B9_u32;
    let samples = source
        .image
        .samples
        .iter()
        .map(|&v| {
            let mut noise = 0_i32;
            for _ in 0..4 {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                noise += (state & 3) as i32;
            }
            (i32::from(v) * 16 + noise + 2).clamp(0, 4095) as u16
        })
        .collect();
    let shape = Shape { bits: 12, ..s };
    Some(Sample {
        id: format!("synthetic12/{}", source.id),
        category: format!("synthetic12 ({})", source.category),
        image: Image::new(shape, samples).ok()?,
    })
}

/// The first JPEG fragment of a DICOM file, or the file itself.
pub fn load_jpeg(path: &Path) -> Result<Vec<u8>> {
    use crate::error::BenchError;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dcm")) {
        let obj = dicom_object::open_file(path)?;
        let pixel = obj.element(dicom_object::Tag(0x7FE0, 0x0010))?;
        let fragments = pixel
            .value()
            .fragments()
            .ok_or(BenchError::Missing("not encapsulated"))?;
        let mut frame = fragments.first().cloned().ok_or(BenchError::Missing("no fragment"))?;
        while frame.last() == Some(&0) && !frame.ends_with(&[0xFF, 0xD9]) {
            frame.pop();
        }
        Ok(frame)
    } else {
        Ok(std::fs::read(path)?)
    }
}

/// A JPEG without `APPn` and COM segments (EXIF, ICC, comments): same pixels, no metadata.
pub fn strip_jpeg_metadata(jpeg: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2.min(jpeg.len())].to_vec();
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
        let marker = jpeg[at + 1];
        let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        if marker == 0xDA {
            break;
        }
        if !matches!(marker, 0xE0..=0xEF | 0xFE) {
            out.extend_from_slice(&jpeg[at..(at + 2 + len).min(jpeg.len())]);
        }
        at += 2 + len;
    }
    out.extend_from_slice(&jpeg[at.min(jpeg.len())..]);
    out
}

/// Every encapsulated frame of a DICOM file (one fragment per frame), or the file itself for a JPEG.
pub fn jpeg_frames(path: &Path) -> Result<Vec<Vec<u8>>> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dcm")) {
        let obj = dicom_object::open_file(path)?;
        let pixel = obj.element(dicom_object::Tag(0x7FE0, 0x0010))?;
        let fragments = pixel
            .value()
            .fragments()
            .ok_or(BenchError::Missing("not encapsulated"))?;
        Ok(fragments
            .iter()
            .map(|f| {
                let mut f = f.clone();
                while f.last() == Some(&0) && !f.ends_with(&[0xFF, 0xD9]) {
                    f.pop();
                }
                f
            })
            .collect())
    } else {
        Ok(vec![std::fs::read(path)?])
    }
}
