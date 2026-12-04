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

/// All frames of an APNG composed onto the canvas as 8-bit RGBA (the default image is skipped when it is not part of
/// the animation); a PNG without animation gives its image as the only frame.
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_limits(png::Limits {
        bytes: usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX),
    });
    let mut reader = decoder.read_info().map_err(|e| Error::corrupt(CODEC, e))?;
    let (w, h) = (reader.info().width as usize, reader.info().height as usize);
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let Some(animation) = reader.info().animation_control else {
        let image = decode(bytes, options)?;
        return Ok(vec![crate::Frame { image, delay_ms: 0 }]);
    };
    let frame_bytes = (w * h * 4) as u64;
    let mut canvas = vec![0u8; w * h * 4];
    let mut frames = Vec::new();
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| Error::corrupt(CODEC, "output size"))?
    ];
    for _ in 0..=animation.num_frames {
        if frames.len() as u32 >= animation.num_frames {
            break;
        }
        let info = match reader.next_frame(&mut buf) {
            Ok(info) => info,
            Err(_) if !frames.is_empty() => break,
            Err(e) => return Err(Error::corrupt(CODEC, e)),
        };
        let Some(control) = reader.info().frame_control else {
            continue;
        };
        crate::animation::check_total(frames.len() + 1, frame_bytes, options)?;
        let (fx, fy, fw, fh) = (
            control.x_offset as usize,
            control.y_offset as usize,
            control.width as usize,
            control.height as usize,
        );
        if fx + fw > w || fy + fh > h {
            return Err(Error::corrupt(CODEC, "frame outside the canvas"));
        }
        let before = (control.dispose_op == png::DisposeOp::Previous).then(|| canvas.clone());
        let channels = info.color_type.samples();
        for y in 0..fh {
            let line = &buf[y * info.line_size..][..fw * channels];
            for x in 0..fw {
                let px = &line[x * channels..][..channels];
                let rgba = match info.color_type {
                    png::ColorType::Grayscale => [px[0], px[0], px[0], 255],
                    png::ColorType::GrayscaleAlpha => [px[0], px[0], px[0], px[1]],
                    png::ColorType::Rgb => [px[0], px[1], px[2], 255],
                    _ => [px[0], px[1], px[2], px[3]],
                };
                let dst = &mut canvas[((fy + y) * w + fx + x) * 4..][..4];
                if control.blend_op == png::BlendOp::Source || rgba[3] == 255 {
                    dst.copy_from_slice(&rgba);
                } else if rgba[3] != 0 {
                    let a = u32::from(rgba[3]);
                    let b = u32::from(dst[3]);
                    let out_a = a * 255 + b * (255 - a);
                    for c in 0..3 {
                        let top = u32::from(rgba[c]) * a * 255;
                        let bottom = u32::from(dst[c]) * b * (255 - a);
                        dst[c] = ((top + bottom + out_a / 2) / out_a.max(1)) as u8;
                    }
                    dst[3] = ((out_a + 127) / 255) as u8;
                }
            }
        }
        let den = if control.delay_den == 0 {
            100
        } else {
            u32::from(control.delay_den)
        };
        let delay_ms = u32::from(control.delay_num) * 1000 / den;
        frames.push(crate::Frame {
            image: Image::from_u8(w as u32, h as u32, ColorType::Rgba, canvas.clone())?,
            delay_ms,
        });
        match control.dispose_op {
            png::DisposeOp::Background => {
                for y in fy..fy + fh {
                    canvas[(y * w + fx) * 4..(y * w + fx + fw) * 4].fill(0);
                }
            }
            png::DisposeOp::Previous => {
                if let Some(before) = before {
                    canvas = before;
                }
            }
            png::DisposeOp::None => {}
        }
    }
    if frames.is_empty() {
        return Err(Error::corrupt(CODEC, "no animation frames"));
    }
    Ok(frames)
}
