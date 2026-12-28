//! Radiance HDR (RGBE, `#?RADIANCE`): flat, old and new run-length scanlines in any of the eight orientations. The
//! radiance is converted to 16-bit RGB as stored: clamped to 0..1 and scaled, without gamma or tone mapping (as
//! `ImageMagick` does). `32-bit_rle_xyze` pixels are converted to RGB with Radiance's primaries.

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Result, prelude::*};

const CODEC: &str = "hdr";
/// Depth of the integer picture [`decode`] gives.
const INTEGER_BITS: u8 = 16;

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
            // every further run pixel in a row holds the next higher byte of the count
            let run = usize::from(p[3]).checked_shl(shift).unwrap_or(0);
            if x == 0 || run > width - x {
                return Err(corrupt("bad old-style run"));
            }
            let previous = out[x - 1];
            out[x..x + run].fill(previous);
            x += run;
            shift = shift.saturating_add(8);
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

/// Where the stored scanlines go: along rows (`Y` first) or columns (`X` first), each axis possibly reversed.
struct Layout {
    width: usize,
    height: usize,
    columns: bool,
    flip_x: bool,
    flip_y: bool,
}

impl Layout {
    fn parse(line: &[u8]) -> Result<Self> {
        let text = core::str::from_utf8(line).map_err(|_| corrupt("bad resolution line"))?;
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [first, a, second, b] = parts[..] else {
            return Err(corrupt("bad resolution line"));
        };
        let columns = match (first, second) {
            ("+Y" | "-Y", "+X" | "-X") => false,
            ("+X" | "-X", "+Y" | "-Y") => true,
            _ => return Err(corrupt("bad axes in the resolution line")),
        };
        let ((x, width), (y, height)) = if columns {
            ((first, a), (second, b))
        } else {
            ((second, b), (first, a))
        };
        let side = |text: &str, what| text.parse::<u32>().map_err(|_| corrupt(what));
        let layout = Self {
            width: side(width, "bad width")? as usize,
            height: side(height, "bad height")? as usize,
            columns,
            flip_x: x == "-X",
            flip_y: y == "+Y",
        };
        if layout.width == 0 || layout.height == 0 {
            return Err(corrupt("empty image"));
        }
        Ok(layout)
    }

    const fn scanline_len(&self) -> usize {
        if self.columns { self.height } else { self.width }
    }

    /// Index in the top-down picture of the first pixel of scanline `line`, and the distance to the next one.
    const fn placement(&self, line: usize) -> (usize, isize) {
        let (x, y) = if self.columns { (line, 0) } else { (0, line) };
        let x = if self.flip_x { self.width - 1 - x } else { x };
        let y = if self.flip_y { self.height - 1 - y } else { y };
        let (forward, reversed) = if self.columns {
            (self.width as isize, self.flip_y)
        } else {
            (1, self.flip_x)
        };
        (y * self.width + x, if reversed { -forward } else { forward })
    }

    /// Reports the rows of a picture cut after `lines` scanlines; whole rows are missing only when scanlines are rows.
    fn record_cut(&self, lines: usize) {
        if self.columns {
            crate::report::record_rows(0, self.height);
        } else if self.flip_y {
            crate::report::record_rows_from_bottom(lines, self.height);
        } else {
            crate::report::record_rows(lines, self.height);
        }
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    decode_float(bytes, options)?.to_image(INTEGER_BITS)
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let Header { layout, .. } = parse_header(bytes)?;
    Ok(crate::Info {
        format: crate::Format::Hdr,
        width: layout.width as u32,
        height: layout.height as u32,
        bits: INTEGER_BITS,
        channels: ColorType::Rgb.channels(),
    })
}

struct Header {
    layout: Layout,
    xyze: bool,
    data: usize,
}

fn parse_header(bytes: &[u8]) -> Result<Header> {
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
    let layout = Layout::parse(line(bytes, &mut at).ok_or_else(|| corrupt("missing resolution"))?)?;
    Ok(Header { layout, xyze, data: at })
}

pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    let Header {
        layout,
        xyze,
        data: mut at,
    } = parse_header(bytes)?;
    let (width, height) = (layout.width, layout.height);
    options.limits.check(width as u32, height as u32, 3, 2)?;
    let mut pixels = vec![[0u8; 4]; width * height];
    for (n, scanline) in pixels.chunks_exact_mut(layout.scanline_len()).enumerate() {
        if let Err(error) = read_scanline(bytes, &mut at, layout.scanline_len(), scanline) {
            if !options.partial || n == 0 {
                return Err(error);
            }
            scanline.fill([0; 4]);
            layout.record_cut(n);
            break;
        }
    }
    if options.strict && at < bytes.len() {
        return Err(corrupt("data after the last scanline"));
    }
    let scales: [f32; 256] = core::array::from_fn(|e| if e == 0 { 0.0 } else { (e as f32 - 136.0).exp2() });
    let mut out = vec![0f32; width * height * 3];
    for (n, scanline) in pixels.chunks_exact(layout.scanline_len()).enumerate() {
        let (first, step) = layout.placement(n);
        for (at, rgbe) in scanline.iter().enumerate() {
            let scale = scales[usize::from(rgbe[3])];
            let dest = &mut out[first.wrapping_add_signed(at as isize * step) * 3..][..3];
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

/// Largest value RGBE can hold: mantissa 255 with the exponent byte 255.
const MAX_RGBE: f32 = 255.0 * f32::from_bits((255 - 136 + 127) << 23);

/// Negative values and NaN become 0, values above [`MAX_RGBE`] (infinity too) are clamped to it.
fn to_rgbe(rgb: [f32; 3]) -> [u8; 4] {
    let rgb = rgb.map(|v| if v > 0.0 { v.min(MAX_RGBE) } else { 0.0 });
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    if max < 1e-32 {
        return [0; 4];
    }
    // the unbiased exponent bits plus one, as `frexp` gives it
    let exponent = (max.to_bits() >> 23) as i32 - 126;
    let scale = f32::from_bits(((8 - exponent + 127) as u32) << 23);
    let byte = |v: f32| (v * scale) as u8;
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
