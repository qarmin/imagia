//! Radiance HDR (RGBE, `#?RADIANCE`): flat, old and new run-length scanlines in any of the eight orientations. The
//! radiance is converted to 16-bit RGB as stored: clamped to 0..1 and scaled, without gamma or tone mapping (as
//! ImageMagick does).
//! Only the `32-bit_rle_rgbe` format; XYZE files are refused.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "hdr";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

pub(crate) fn is_hdr(bytes: &[u8]) -> bool {
    bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE")
}

fn line<'a>(bytes: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let rest = bytes.get(*at..)?;
    let end = rest.iter().position(|&b| b == b'\n')?;
    *at += end + 1;
    Some(&rest[..end])
}

fn read_scanline(bytes: &[u8], at: &mut usize, width: usize, out: &mut [[u8; 4]]) -> Result<()> {
    let truncated = || corrupt("truncated pixel data");
    let head = bytes.get(*at..*at + 4).ok_or_else(truncated)?;
    let new_rle = (8..0x8000).contains(&width) && head[0] == 2 && head[1] == 2 && head[2] & 0x80 == 0;
    if new_rle {
        if usize::from(head[2]) << 8 | usize::from(head[3]) != width {
            return Err(corrupt("scanline length mismatch"));
        }
        *at += 4;
        for channel in 0..4 {
            let mut x = 0;
            while x < width {
                let count = usize::from(*bytes.get(*at).ok_or_else(truncated)?);
                *at += 1;
                if count > 128 {
                    let run = count - 128;
                    let value = *bytes.get(*at).ok_or_else(truncated)?;
                    *at += 1;
                    if x + run > width {
                        return Err(corrupt("run past the scanline"));
                    }
                    out[x..x + run].iter_mut().for_each(|p| p[channel] = value);
                    x += run;
                } else {
                    if count == 0 || x + count > width {
                        return Err(corrupt("bad literal run"));
                    }
                    let values = bytes.get(*at..*at + count).ok_or_else(truncated)?;
                    *at += count;
                    for (p, &v) in out[x..x + count].iter_mut().zip(values) {
                        p[channel] = v;
                    }
                    x += count;
                }
            }
        }
        return Ok(());
    }
    let mut x = 0;
    let mut shift = 0u32;
    while x < width {
        let p = bytes.get(*at..*at + 4).ok_or_else(truncated)?;
        *at += 4;
        if p[..3] == [1, 1, 1] {
            let run = usize::from(p[3]) << shift;
            if x == 0 || x + run > width {
                return Err(corrupt("bad old-style run"));
            }
            let previous = out[x - 1];
            out[x..x + run].fill(previous);
            x += run;
            shift += 8;
        } else {
            out[x] = [p[0], p[1], p[2], p[3]];
            x += 1;
            shift = 0;
        }
    }
    Ok(())
}

fn to_u16(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round() as u16
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_hdr(bytes) {
        return Err(corrupt("not a Radiance file"));
    }
    let mut at = 0;
    line(bytes, &mut at).ok_or_else(|| corrupt("truncated header"))?;
    loop {
        let l = line(bytes, &mut at).ok_or_else(|| corrupt("truncated header"))?;
        if l.is_empty() {
            break;
        }
        if let Some(format) = l.strip_prefix(b"FORMAT=")
            && format != b"32-bit_rle_rgbe"
        {
            return Err(Error::unsupported(CODEC, "only the 32-bit_rle_rgbe format"));
        }
    }
    let resolution = line(bytes, &mut at).ok_or_else(|| corrupt("missing resolution"))?;
    let text = std::str::from_utf8(resolution).map_err(|_| corrupt("bad resolution line"))?;
    let parts: Vec<&str> = text.split_whitespace().collect();
    let [first, a, second, b] = parts[..] else {
        return Err(corrupt("bad resolution line"));
    };
    if !first.ends_with('Y') || !second.ends_with('X') {
        return Err(Error::unsupported(CODEC, "column-major scanlines"));
    }
    let (height, width): (usize, usize) = (
        a.parse().map_err(|_| corrupt("bad height"))?,
        b.parse().map_err(|_| corrupt("bad width"))?,
    );
    if width == 0 || height == 0 {
        return Err(corrupt("empty image"));
    }
    options.limits.check(width as u32, height as u32, 3, 2)?;
    let (flip_y, flip_x) = (first.starts_with('+'), second.starts_with('-'));
    let mut pixels = vec![[0u8; 4]; width * height];
    for row in pixels.chunks_exact_mut(width) {
        read_scanline(bytes, &mut at, width, row)?;
    }
    let mut out = vec![0u16; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            let rgbe = pixels[y * width + x];
            let scale = if rgbe[3] == 0 {
                0.0
            } else {
                (f32::from(rgbe[3]) - 136.0).exp2()
            };
            let (dx, dy) = (
                if flip_x { width - 1 - x } else { x },
                if flip_y { height - 1 - y } else { y },
            );
            let dest = &mut out[(dy * width + dx) * 3..][..3];
            for c in 0..3 {
                dest[c] = to_u16(f32::from(rgbe[c]) * scale);
            }
        }
    }
    Image::from_u16(width as u32, height as u32, 16, ColorType::Rgb, out)
}
