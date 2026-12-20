//! Radiance HDR (RGBE, `#?RADIANCE`): flat, old and new run-length scanlines in any of the eight orientations. The
//! radiance is converted to 16-bit RGB as stored: clamped to 0..1 and scaled, without gamma or tone mapping (as
//! `ImageMagick` does).
//! `32-bit_rle_rgbe` and `32-bit_rle_xyze` (converted to RGB with Radiance's primaries).

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Result, prelude::*};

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
    let truncated = || corrupt("truncated pixel data").with_kind(crate::ErrorKind::Truncated);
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

/// Radiance's `xyz2rgbmat` (`spec_rgb.c`) for its default primaries (0.640/0.330, 0.290/0.600, 0.150/0.060) and an
/// equal-energy white point.
const XYZ_TO_RGB: [[f32; 3]; 3] = [
    [2.565313, -1.16685, -0.398463],
    [-1.022108, 1.978287, 0.043822],
    [0.074724, -0.251940, 1.177215],
];

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    decode_float(bytes, options)?.to_image(16)
}

pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    if !is_hdr(bytes) {
        return Err(corrupt("not a Radiance file").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut at = 0;
    line(bytes, &mut at).ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
    let mut xyze = false;
    loop {
        let l =
            line(bytes, &mut at).ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
        if l.is_empty() {
            break;
        }
        if let Some(format) = l.strip_prefix(b"FORMAT=") {
            match format {
                b"32-bit_rle_rgbe" => {}
                b"32-bit_rle_xyze" => xyze = true,
                _ => return Err(Error::unsupported(CODEC, "only the 32-bit_rle_rgbe and _xyze formats")),
            }
        }
    }
    let resolution = line(bytes, &mut at).ok_or_else(|| corrupt("missing resolution"))?;
    let text = core::str::from_utf8(resolution).map_err(|_| corrupt("bad resolution line"))?;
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
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        if let Err(error) = read_scanline(bytes, &mut at, width, row) {
            if !options.partial || y == 0 {
                return Err(error);
            }
            row.fill([0; 4]);
            crate::report::record_rows(y, height);
            break;
        }
    }
    if options.strict && at < bytes.len() {
        return Err(corrupt("data after the last scanline"));
    }
    let scales: [f32; 256] = core::array::from_fn(|e| if e == 0 { 0.0 } else { (e as f32 - 136.0).exp2() });
    let mut out = vec![0f32; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            let rgbe = pixels[y * width + x];
            let scale = scales[usize::from(rgbe[3])];
            let (dx, dy) = (
                if flip_x { width - 1 - x } else { x },
                if flip_y { height - 1 - y } else { y },
            );
            let dest = &mut out[(dy * width + dx) * 3..][..3];
            for c in 0..3 {
                dest[c] = f32::from(rgbe[c]) * scale;
            }
            if xyze {
                let [x, y, z] = [dest[0], dest[1], dest[2]];
                for (c, row) in XYZ_TO_RGB.iter().enumerate() {
                    dest[c] = row[0] * x + row[1] * y + row[2] * z;
                }
            }
        }
    }
    FloatImage::new(width as u32, height as u32, ColorType::Rgb, out)
}

fn to_rgbe(rgb: [f32; 3]) -> [u8; 4] {
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    if max < 1e-32 {
        return [0; 4];
    }
    let exponent = max.log2().floor() as i32 + 1;
    let scale = 256.0 / f32::from_bits(((exponent + 127) as u32) << 23);
    let byte = |v: f32| (v * scale).clamp(0.0, 255.0) as u8;
    [byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), (exponent + 128) as u8]
}

fn write_channel(out: &mut Vec<u8>, values: &[u8]) {
    let mut x = 0;
    while x < values.len() {
        let run = values[x..].iter().take(127).take_while(|&&v| v == values[x]).count();
        if run >= 4 {
            out.extend_from_slice(&[128 + run as u8, values[x]]);
            x += run;
            continue;
        }
        let mut end = x + 1;
        while end < values.len() && end - x < 128 {
            let ahead = values[end..].iter().take(4).take_while(|&&v| v == values[end]).count();
            if ahead >= 4 {
                break;
            }
            end += 1;
        }
        out.push((end - x) as u8);
        out.extend_from_slice(&values[x..end]);
        x = end;
    }
}

/// RGB radiance from the samples scaled to 0..1 (gray is repeated, alpha dropped); rows are run-length coded when the
/// width allows it. Precision is the 8-bit mantissa of RGBE.
pub(crate) fn encode(image: &Image) -> Vec<u8> {
    encode_float(&FloatImage::from_image(image))
}

pub(crate) fn encode_float(image: &FloatImage) -> Vec<u8> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let channels = image.color().channels();
    let sample = |i: usize| image.data().get(i).copied().unwrap_or(0.0);
    let mut out = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {height} +X {width}\n").into_bytes();
    let use_rle = (8..0x8000).contains(&width);
    let mut row = vec![[0u8; 4]; width];
    let mut plane = vec![0u8; width];
    for y in 0..height {
        for (x, px) in row.iter_mut().enumerate() {
            let at = (y * width + x) * channels;
            let rgb = if image.color().is_gray() {
                [sample(at); 3]
            } else {
                [sample(at), sample(at + 1), sample(at + 2)]
            };
            *px = to_rgbe(rgb);
        }
        if use_rle {
            out.extend_from_slice(&[2, 2, (width >> 8) as u8, (width & 0xFF) as u8]);
            for c in 0..4 {
                for (p, px) in plane.iter_mut().zip(&row) {
                    *p = px[c];
                }
                write_channel(&mut out, &plane);
            }
        } else {
            out.extend(row.iter().flatten());
        }
    }
    out
}
