//! PNG through the `png` crate. Palette, low bit depths and tRNS are expanded; 16-bit stays 16-bit.
//! Images of 9-15 bits are written as 16-bit with their values unchanged (they read back as 16-bit).

use std::io::Cursor;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "png";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    decoder.set_limits(png::Limits {
        bytes: usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX),
    });
    let mut reader = decoder.read_info().map_err(|e| Error::corrupt(CODEC, e))?;
    let (w, h) = (reader.info().width, reader.info().height);
    options.limits.check(w, h, 4, 2)?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| Error::corrupt(CODEC, "output size"))?
    ];
    let frame = reader.next_frame(&mut buf).map_err(|e| Error::corrupt(CODEC, e))?;
    buf.truncate(frame.buffer_size());
    let color = match frame.color_type {
        png::ColorType::Grayscale => ColorType::Gray,
        png::ColorType::GrayscaleAlpha => ColorType::GrayAlpha,
        png::ColorType::Rgb => ColorType::Rgb,
        png::ColorType::Rgba => ColorType::Rgba,
        png::ColorType::Indexed => return Err(Error::corrupt(CODEC, "palette not expanded")),
    };
    let row = frame.line_size;
    let samples_per_row = w as usize * color.channels();
    if frame.bit_depth == png::BitDepth::Sixteen {
        let data = buf
            .chunks_exact(row)
            .flat_map(|r| {
                r[..samples_per_row * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&p| u16::from_be_bytes(p))
            })
            .collect();
        Image::from_u16(w, h, 16, color, data)
    } else {
        let data = buf
            .chunks_exact(row)
            .flat_map(|r| r[..samples_per_row].iter().copied())
            .collect();
        Image::from_u8(w, h, color, data)
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width(), image.height());
    encoder.set_color(match image.color() {
        ColorType::Gray => png::ColorType::Grayscale,
        ColorType::GrayAlpha => png::ColorType::GrayscaleAlpha,
        ColorType::Rgb => png::ColorType::Rgb,
        ColorType::Rgba => png::ColorType::Rgba,
    });
    let data = match image.pixels() {
        Pixels::U8(v) => {
            encoder.set_depth(png::BitDepth::Eight);
            v.clone()
        }
        Pixels::U16(v) => {
            encoder.set_depth(png::BitDepth::Sixteen);
            v.iter().flat_map(|s| s.to_be_bytes()).collect()
        }
    };
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| Error::unsupported(CODEC, e))?;
    writer
        .write_image_data(&data)
        .map_err(|e| Error::unsupported(CODEC, e))?;
    writer.finish().map_err(|e| Error::unsupported(CODEC, e))?;
    Ok(out)
}
