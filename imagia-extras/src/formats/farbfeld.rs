//! farbfeld (<https://tools.suckless.org/farbfeld>): always 16-bit RGBA. Encoding widens every image to that.

use imagia::{ColorType, Image, Result};

use crate::{
    Options,
    support::{corrupt, unsupported},
};

const CODEC: &str = "farbfeld";
const HEADER: usize = 16;

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if bytes.len() < HEADER || &bytes[..8] != b"farbfeld" {
        return Err(corrupt(CODEC, "missing header"));
    }
    let width = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let height = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    options.limits.check(width, height, 4, 2)?;
    let samples = width as usize * height as usize * 4;
    let body = &bytes[HEADER..];
    let data = match body.get(..samples * 2) {
        Some(data) => data,
        None if options.partial => body,
        None => return Err(corrupt(CODEC, "truncated data")),
    };
    let mut pixels: Vec<u16> = data.as_chunks::<2>().0.iter().map(|&s| u16::from_be_bytes(s)).collect();
    pixels.resize(samples, 0);
    Image::from_u16(width, height, 16, ColorType::Rgba, pixels)
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let max = u32::from(image.max_value());
    let wide = |v: u16| ((u32::from(v) * 65535 + max / 2) / max) as u16;
    let samples = image.samples_u16();
    let channels = image.channels();
    let mut out = Vec::with_capacity(HEADER + image.pixel_count() * 8);
    out.extend_from_slice(b"farbfeld");
    out.extend_from_slice(&image.width().to_be_bytes());
    out.extend_from_slice(&image.height().to_be_bytes());
    for p in samples.chunks_exact(channels) {
        let rgba = match image.color() {
            ColorType::Gray => [p[0], p[0], p[0], image.max_value()],
            ColorType::GrayAlpha => [p[0], p[0], p[0], p[1]],
            ColorType::Rgb => [p[0], p[1], p[2], image.max_value()],
            ColorType::Rgba => [p[0], p[1], p[2], p[3]],
            ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
        };
        for v in rgba {
            out.extend_from_slice(&wide(v).to_be_bytes());
        }
    }
    Ok(out)
}
