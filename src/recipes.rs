use crate::ops::{auto_window, window};
use crate::{ColorType, Encode, Format, Image, Result, Scale, decode_scaled, info};

/// JPEG thumbnail whose sides are both at least `min_side` (unless the image is smaller), from any format
/// imgalifier decodes. JPEG input shrinks in the DCT domain (1/2, 1/4, 1/8), everything else is averaged
/// down by the same factors after decoding. Images above 8 bits are windowed to the 0.5-99.5 percentile
/// range, alpha is dropped.
pub fn thumbnail(bytes: &[u8], min_side: u32, quality: u8) -> Result<Vec<u8>> {
    let header = info(bytes)?;
    let scale = Scale::largest_keeping(header.width, header.height, min_side);
    let image = decode_scaled(bytes, scale)?;
    displayable(image).encode(Encode::Jpeg {
        quality,
        subsampling: crate::Subsampling::S420,
    })
}

/// 8-bit gray or RGB, as a lossy JPEG needs.
fn displayable(image: Image) -> Image {
    let image = if image.bits() > 8 {
        window(&image, auto_window(&image))
    } else {
        image
    };
    match image.color() {
        ColorType::GrayAlpha => image.to_color(ColorType::Gray),
        ColorType::Rgba => image.to_color(ColorType::Rgb),
        _ => image,
    }
}

/// Decodes `bytes` (any supported format) and encodes it as `to`. A lossy target gets an 8-bit image
/// (windowed like `thumbnail`), a lossless one the samples as they are.
pub fn transcode(bytes: &[u8], to: Encode) -> Result<Vec<u8>> {
    let image = crate::decode(bytes)?;
    let image = if matches!(to.format(), Format::Jpeg) {
        displayable(image)
    } else {
        image
    };
    image.encode(to)
}
