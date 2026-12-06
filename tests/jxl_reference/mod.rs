//! jxl-oxide as the reference decoder of the differential tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Image};

fn render(image: &jxl_oxide::JxlImage, index: usize) -> Result<(Image, u32), String> {
    let (w, h) = (image.width(), image.height());
    let bits = image.image_header().metadata.bit_depth.bits_per_sample().clamp(1, 16) as u8;
    let render = image.render_frame(index).map_err(|e| e.to_string())?;
    let duration = render.duration();
    let mut stream = render.stream();
    let color = match stream.channels() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let mut buf = vec![0_u16; w as usize * h as usize * color.channels()];
    if stream.write_to_buffer(&mut buf) != buf.len() {
        return Err("short render".into());
    }
    let max = (1u32 << bits) - 1;
    let samples = buf
        .into_iter()
        .map(|v| ((u32::from(v) * max + 32767) / 65535) as u16)
        .collect();
    Ok((
        Image::from_samples(w, h, bits, color, samples).map_err(|e| e.to_string())?,
        duration,
    ))
}

fn open(bytes: &[u8]) -> Result<jxl_oxide::JxlImage, String> {
    jxl_oxide::JxlImage::builder()
        .pool(jxl_oxide::JxlThreadPool::none())
        .read(std::io::Cursor::new(bytes))
        .map_err(|e| e.to_string())
}

/// The first frame.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    caught(|| Ok(render(&open(bytes)?, 0)?.0))
}

/// jxl-oxide panics on a few hostile files; that counts as an error of the reference.
fn caught<T>(f: impl FnOnce() -> Result<T, String> + std::panic::UnwindSafe) -> Result<T, String> {
    std::panic::catch_unwind(f).unwrap_or_else(|_| Err("jxl-oxide panicked".into()))
}

/// Every keyframe with its delay in milliseconds.
pub fn decode_frames(bytes: &[u8]) -> Result<Vec<(Image, u32)>, String> {
    caught(|| frames(bytes))
}

fn frames(bytes: &[u8]) -> Result<Vec<(Image, u32)>, String> {
    let image = open(bytes)?;
    let ticks = image
        .image_header()
        .metadata
        .animation
        .as_ref()
        .map(|a| (u64::from(a.tps_numerator), u64::from(a.tps_denominator)));
    (0..image.num_loaded_keyframes().max(1))
        .map(|index| {
            let (frame, duration) = render(&image, index)?;
            let delay = ticks.map_or(0, |(n, d)| {
                if n == 0 {
                    0
                } else {
                    (u64::from(duration) * 1000 * d / n) as u32
                }
            });
            Ok((frame, delay))
        })
        .collect()
}
