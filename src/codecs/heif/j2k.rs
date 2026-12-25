//! JPEG 2000 (`j2k1`) items of HEIF files: the item data is a codestream, decoded by the crate's J2K codec. RGB is
//! handed on as G, B, R planes with the identity matrix, like uncompressed items.

use crate::{
    ColorType, Limits, Pixels, Scale,
    codecs::{
        DecodeOptions,
        heif::{
            error::{Error, Result},
            image::{ChromaFormat, ColorInfo, YuvImage},
        },
    },
    prelude::*,
};

/// `identity`: the item's nclx matrix is 0 (components are R, G, B); otherwise they are Y, Cb, Cr as coded.
pub fn decode(payload: &[u8], max_pixels: u64, identity: bool) -> Result<(YuvImage, Option<YuvImage>)> {
    let limits = Limits {
        max_pixels,
        ..Limits::default()
    };
    let image = crate::codecs::j2k::decode(
        payload,
        &DecodeOptions {
            scale: Scale::Full,
            limits,
            threads: 1,
            partial: false,
            ..Default::default()
        },
    )
    .map_err(|_| Error::Invalid("JPEG 2000 item data"))?;
    let samples: Vec<u16> = match image.pixels() {
        Pixels::U8(v) => v.iter().map(|&s| u16::from(s)).collect(),
        Pixels::U16(v) => v.clone(),
    };
    let (width, height, bits) = (image.width(), image.height(), image.bits());
    let channels = image.channels();
    let gray = matches!(image.color(), ColorType::Gray | ColorType::GrayAlpha);
    let chroma = if gray {
        ChromaFormat::Monochrome
    } else {
        ChromaFormat::Yuv444
    };
    let mut yuv = YuvImage::new(width, height, bits, chroma)?;
    yuv.color = ColorInfo {
        primaries: 1,
        transfer: 13,
        matrix: if gray || !identity { 6 } else { 0 },
        full_range: true,
    };
    let colour_channels = if gray { 1 } else { 3 };
    let order: &[usize] = if gray {
        &[0]
    } else if identity {
        &[1, 2, 0]
    } else {
        &[0, 1, 2]
    };
    let mut alpha = if image.color().has_alpha() {
        let mut a = YuvImage::new(width, height, bits, ChromaFormat::Monochrome)?;
        a.color = yuv.color;
        a.color.matrix = 6;
        Some(a)
    } else {
        None
    };
    for (i, px) in samples.chunks_exact(channels).enumerate() {
        for (plane, &source) in yuv.planes.iter_mut().zip(order).take(colour_channels) {
            if let Some(slot) = plane.get_mut(i) {
                *slot = px[source];
            }
        }
        if let Some(a) = alpha.as_mut()
            && let Some(slot) = a.planes[0].get_mut(i)
        {
            *slot = px[channels - 1];
        }
    }
    Ok((yuv, alpha))
}
