//! JPEG (`jpeg`) items of HEIF files, decoded to full-range BT.601 YCbCr like libjpeg does.

use crate::codecs::heif::error::{Error, Result};
use crate::codecs::heif::image::{ChromaFormat, ColorInfo, YuvImage};

pub fn decode(payload: &[u8], max_pixels: u64) -> Result<YuvImage> {
    let limits = crate::Limits {
        max_pixels,
        ..crate::Limits::default()
    };
    let (w, h, planes) = crate::codecs::jpeg::decode_planes(payload, &limits).map_err(|e| match e {
        crate::Error::LimitExceeded { .. } => Error::LimitExceeded("image pixels"),
        crate::Error::Unsupported { .. } => Error::Unsupported("JPEG colour space"),
        _ => Error::Invalid("JPEG data"),
    })?;
    let gray = planes.len() == 1;
    let (width, height) = (
        u32::try_from(w).map_err(|_| Error::Invalid("JPEG size"))?,
        u32::try_from(h).map_err(|_| Error::Invalid("JPEG size"))?,
    );
    let chroma = if gray {
        ChromaFormat::Monochrome
    } else {
        ChromaFormat::Yuv444
    };
    let mut yuv = YuvImage::new(width, height, 8, chroma)?;
    yuv.color = ColorInfo {
        primaries: 1,
        transfer: 13,
        matrix: 6,
        full_range: true,
    };
    for (dst, src) in yuv.planes.iter_mut().zip(&planes) {
        for (slot, &v) in dst.iter_mut().zip(src) {
            *slot = u16::from(v);
        }
    }
    Ok(yuv)
}
