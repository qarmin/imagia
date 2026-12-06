//! Camera raw (DNG and the formats rawler knows) developed with rawler's default pipeline (demosaic,
//! white balance, colour calibration, sRGB) to 16-bit RGB.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "raw";

/// rawler allocates `count * size` bytes for every TIFF entry before looking at the file length (a fuzzer found a 4 GiB
/// allocation), so entries that point outside the file are rejected here, in the IFD chain and the nested IFDs.
fn check_tiff_entries(bytes: &[u8]) -> Result<()> {
    let little = match bytes.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Ok(()),
    };
    let u16_at = |at: usize| {
        bytes.get(at..at.checked_add(2)?).map(|b| {
            if little {
                u16::from_le_bytes([b[0], b[1]])
            } else {
                u16::from_be_bytes([b[0], b[1]])
            }
        })
    };
    let u32_at = |at: usize| {
        bytes.get(at..at.checked_add(4)?).map(|b| {
            let b = [b[0], b[1], b[2], b[3]];
            if little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            }
        })
    };
    let mut queue = vec![u32_at(4).ok_or_else(|| Error::corrupt(CODEC, "truncated header"))? as usize];
    let mut seen = Vec::new();
    while let Some(ifd) = queue.pop() {
        if ifd == 0 || seen.contains(&ifd) || seen.len() >= 64 {
            continue;
        }
        seen.push(ifd);
        let Some(count) = u16_at(ifd) else { continue };
        for i in 0..usize::from(count) {
            let at = ifd + 2 + 12 * i;
            let (Some(tag), Some(kind), Some(n)) = (u16_at(at), u16_at(at + 2), u32_at(at + 4)) else {
                break;
            };
            let unit = match kind {
                3 | 8 => 2u64,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 | 16..=18 => 8,
                _ => 1,
            };
            let size = unit * u64::from(n);
            if size > bytes.len() as u64 {
                return Err(Error::corrupt(CODEC, "TIFF entry larger than the file"));
            }
            if matches!(tag, 330 | 34665 | 34853 | 40965) && (kind == 4 || kind == 13) {
                if size <= 4 {
                    queue.extend(u32_at(at + 8).map(|o| o as usize));
                } else if let Some(list) = u32_at(at + 8) {
                    queue.extend(
                        (0..n as usize)
                            .filter_map(|k| u32_at(list as usize + 4 * k))
                            .map(|o| o as usize),
                    );
                }
            }
        }
        queue.extend(u32_at(ifd + 2 + 12 * usize::from(count)).map(|o| o as usize));
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    check_tiff_entries(bytes)?;
    let source = rawler::rawsource::RawSource::new_from_slice(bytes);
    let params = rawler::decoders::RawDecodeParams::default();
    let decoder = rawler::get_decoder(&source).map_err(|e| Error::corrupt(CODEC, e))?;
    let orientation = if options.orient {
        decoder
            .raw_metadata(&source, &params)
            .ok()
            .and_then(|m| m.exif.orientation)
            .and_then(crate::ops::Orientation::from_exif)
    } else {
        None
    };
    let preview = if options.raw_preview {
        embedded_picture(decoder.as_ref(), &source, &params, options)?
    } else {
        None
    };
    let image = match preview {
        Some(image) => image,
        None => develop(&source, &params, options)?,
    };
    Ok(match orientation {
        Some(o) => image.apply_orientation(o),
        None => image,
    })
}

fn embedded_picture(
    decoder: &dyn rawler::decoders::Decoder,
    source: &rawler::rawsource::RawSource,
    params: &rawler::decoders::RawDecodeParams,
    options: &DecodeOptions,
) -> Result<Option<Image>> {
    let pictures = [
        decoder.full_image(source, params),
        decoder.preview_image(source, params),
        decoder.thumbnail_image(source, params),
    ];
    for picture in pictures.into_iter().flatten().flatten() {
        options.limits.check(picture.width(), picture.height(), 3, 1)?;
        if let Ok(image) = from_dynamic(picture) {
            return Ok(Some(image));
        }
    }
    Ok(None)
}

fn develop(
    source: &rawler::rawsource::RawSource,
    params: &rawler::decoders::RawDecodeParams,
    options: &DecodeOptions,
) -> Result<Image> {
    let raw = rawler::decode(source, params).map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(raw.width as u32, raw.height as u32, 3, 2)?;
    let developed = rawler::imgop::develop::RawDevelop::default()
        .develop_intermediate(&raw)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let image = developed
        .to_dynamic_image()
        .ok_or_else(|| Error::corrupt(CODEC, "develop produced no image"))?;
    from_dynamic(image)
}

fn from_dynamic(image: image::DynamicImage) -> Result<Image> {
    let (w, h) = (image.width(), image.height());
    match image {
        image::DynamicImage::ImageLuma8(b) => Image::from_u8(w, h, ColorType::Gray, b.into_raw()),
        image::DynamicImage::ImageRgb8(b) => Image::from_u8(w, h, ColorType::Rgb, b.into_raw()),
        image::DynamicImage::ImageRgba8(b) => Image::from_u8(w, h, ColorType::Rgba, b.into_raw()),
        image::DynamicImage::ImageLuma16(b) => Image::from_u16(w, h, 16, ColorType::Gray, b.into_raw()),
        image::DynamicImage::ImageRgb16(b) => Image::from_u16(w, h, 16, ColorType::Rgb, b.into_raw()),
        image::DynamicImage::ImageRgba16(b) => Image::from_u16(w, h, 16, ColorType::Rgba, b.into_raw()),
        other => Err(Error::unsupported(CODEC, format!("developed as {:?}", other.color()))),
    }
}
