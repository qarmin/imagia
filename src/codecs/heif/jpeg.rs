//! JPEG (`jpeg`) items of HEIF files, decoded with zune-jpeg to full-range BT.601 YCbCr like libjpeg does.

use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use crate::codecs::heif::error::{Error, Result};
use crate::codecs::heif::image::{ChromaFormat, ColorInfo, YuvImage};

pub fn decode(payload: &[u8], max_pixels: u64) -> Result<YuvImage> {
    let mut probe = JpegDecoder::new(ZCursor::new(payload));
    probe.decode_headers().map_err(|_| Error::Invalid("JPEG headers"))?;
    let gray = match probe.input_colorspace() {
        Some(ColorSpace::YCbCr) => false,
        Some(ColorSpace::Luma) => true,
        _ => return Err(Error::Unsupported("JPEG colour space")),
    };
    let (w, h) = probe.dimensions().ok_or(Error::Invalid("JPEG without size"))?;
    if (w as u64) * (h as u64) > max_pixels {
        return Err(Error::LimitExceeded("image pixels"));
    }
    let out = if gray { ColorSpace::Luma } else { ColorSpace::YCbCr };
    let options = DecoderOptions::default().jpeg_set_out_colorspace(out);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(payload), options);
    let pixels = decoder.decode().map_err(|_| Error::Invalid("JPEG data"))?;
    let (w, h) = decoder.dimensions().ok_or(Error::Invalid("JPEG without size"))?;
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
    let channels = if gray { 1 } else { 3 };
    if pixels.len() < w * h * channels {
        return Err(Error::Invalid("JPEG pixel buffer"));
    }
    for (i, px) in pixels.chunks_exact(channels).enumerate() {
        for (plane, &v) in yuv.planes.iter_mut().zip(px) {
            if let Some(slot) = plane.get_mut(i) {
                *slot = u16::from(v);
            }
        }
    }
    Ok(yuv)
}
