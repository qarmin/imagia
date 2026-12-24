//! X window dump (XWD version 7): `ZPixmap` images with 1, 2, 4 or 8 bits through the colormap, or 16, 24 and 32 bits
//! per pixel through the channel masks, either byte order. Decodes to 8-bit RGB (8-bit images with a gray colormap and 1-bit images
//! without a colormap become gray). Encodes 8-bit gray and RGB as 24-bit `TrueColor` in 32 bits per pixel.

use imagia::{ColorType, Error, Image, Pixels, Result};

use crate::{Options, support::unsupported};

const CODEC: &str = "xwd";
const HEADER: usize = 100;
/// The byte of a pixel outside the channel masks; ffmpeg takes it for alpha, so zero would make the picture transparent there.
const UNUSED: u8 = 0xFF;

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
}

struct Header {
    format: u32,
    gray_visual: bool,
    width: usize,
    height: usize,
    msb_first: bool,
    bit_order_msb: bool,
    bits_per_pixel: usize,
    bytes_per_line: usize,
    masks: [u32; 3],
    colors: usize,
    data_at: usize,
}

fn parse(bytes: &[u8]) -> Result<Header> {
    let field = |i: usize| -> Result<u32> {
        let b = bytes.get(4 * i..4 * i + 4).ok_or_else(|| corrupt("truncated header"))?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let (size, version) = (field(0)? as usize, field(1)?);
    if version != 7 || size < HEADER {
        return Err(corrupt("not an XWD version 7 file"));
    }
    let colors = field(19)? as usize;
    let data_at = colors
        .checked_mul(12)
        .and_then(|c| c.checked_add(size))
        .ok_or_else(|| corrupt("bad colormap size"))?;
    Ok(Header {
        format: field(2)?,
        gray_visual: field(13)? <= 1,
        width: field(4)? as usize,
        height: field(5)? as usize,
        msb_first: field(7)? == 1,
        bit_order_msb: field(9)? == 1,
        bits_per_pixel: field(11)? as usize,
        bytes_per_line: field(12)? as usize,
        masks: [field(14)?, field(15)?, field(16)?],
        colors,
        data_at,
    })
}

fn expand(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = u64::from(mask >> shift);
    ((u64::from((value & mask) >> shift) * 255 + max / 2) / max) as u8
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let h = parse(bytes)?;
    if h.format != 2 {
        return Err(unsupported(CODEC, "only ZPixmap images"));
    }
    if h.width == 0 || h.height == 0 {
        return Err(corrupt("empty image"));
    }
    options.limits.check(h.width as u32, h.height as u32, 3, 1)?;
    let bpp = h.bits_per_pixel;
    if !matches!(bpp, 1 | 2 | 4 | 8 | 16 | 24 | 32) || h.bytes_per_line < (h.width * bpp).div_ceil(8) {
        return Err(corrupt("bad pixel layout"));
    }
    let size = h
        .bytes_per_line
        .checked_mul(h.height)
        .ok_or_else(|| corrupt("bad size"))?;
    let data = h
        .data_at
        .checked_add(size)
        .and_then(|end| bytes.get(h.data_at..end))
        .ok_or_else(|| corrupt("truncated pixel data"))?;
    let mut colormap = Vec::with_capacity(h.colors);
    for i in 0..h.colors {
        let e = bytes
            .get(parse_size(bytes) + 12 * i..parse_size(bytes) + 12 * i + 12)
            .ok_or_else(|| corrupt("truncated colormap"))?;
        let pixel = u32::from_be_bytes([e[0], e[1], e[2], e[3]]);
        let level = |at: usize| ((u32::from(u16::from_be_bytes([e[at], e[at + 1]])) + 128) / 257) as u8;
        colormap.push((pixel, [level(4), level(6), level(8)]));
    }
    let w = h.width;
    let rows = data.chunks_exact(h.bytes_per_line);
    if bpp <= 8 {
        if colormap.is_empty() && bpp == 1 {
            let mut out = Vec::with_capacity(w * h.height);
            for row in rows {
                out.extend((0..w).map(|x| bit_at(row, x, 1, h.bit_order_msb)));
            }
            return Image::new(w as u32, h.height as u32, 1, ColorType::Gray, Pixels::U8(out));
        }
        let gray = bpp == 8
            && (h.gray_visual || (!colormap.is_empty() && colormap.iter().all(|(_, c)| c[0] == c[1] && c[1] == c[2])));
        let lut: Vec<Option<[u8; 3]>> = (0..1u32 << bpp)
            .map(|v| {
                colormap
                    .iter()
                    .find(|(pixel, _)| *pixel == v)
                    .or_else(|| colormap.get(v as usize))
                    .map(|entry| entry.1)
            })
            .collect();
        let mut out = Vec::with_capacity(w * h.height * 3);
        for row in rows {
            for x in 0..w {
                let entry = lut[usize::from(bit_at(row, x, bpp, h.bit_order_msb))]
                    .ok_or_else(|| corrupt("pixel outside the colormap"))?;
                if gray {
                    out.push(entry[0]);
                } else {
                    out.extend_from_slice(&entry);
                }
            }
        }
        let color = if gray { ColorType::Gray } else { ColorType::Rgb };
        return Image::new(w as u32, h.height as u32, 8, color, Pixels::U8(out));
    }
    let step = bpp / 8;
    let mut out = Vec::with_capacity(w * h.height * 3);
    let byte_field = |m: u32| {
        let shift = m.trailing_zeros();
        (m != 0 && m >> shift == 0xFF && (shift as usize) < bpp).then_some(shift)
    };
    let shifts = match (byte_field(h.masks[0]), byte_field(h.masks[1]), byte_field(h.masks[2])) {
        (Some(r), Some(g), Some(b)) if (step == 3 || step == 4) && r % 8 == 0 && g % 8 == 0 && b % 8 == 0 => {
            Some([r, g, b])
        }
        _ => None,
    };
    if let Some(shifts) = shifts {
        let at = |s: u32| {
            let i = (s / 8) as usize;
            if h.msb_first { step - 1 - i } else { i }
        };
        let [r, g, b] = shifts.map(at);
        for row in rows {
            let row = &row[..w * step];
            if step == 4 {
                out.extend(row.as_chunks::<4>().0.iter().flat_map(|px| [px[r], px[g], px[b]]));
            } else {
                out.extend(row.as_chunks::<3>().0.iter().flat_map(|px| [px[r], px[g], px[b]]));
            }
        }
        return Image::new(w as u32, h.height as u32, 8, ColorType::Rgb, Pixels::U8(out));
    }
    for row in rows {
        for px in row.chunks_exact(step).take(w) {
            let v = px.iter().enumerate().fold(0u32, |a, (i, &b)| {
                let at = if h.msb_first { step - 1 - i } else { i };
                a | u32::from(b) << (8 * at)
            });
            out.extend(h.masks.iter().map(|&m| expand(v, m)));
        }
    }
    Image::new(w as u32, h.height as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn parse_size(bytes: &[u8]) -> usize {
    bytes
        .get(..4)
        .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn bit_at(row: &[u8], x: usize, bits: usize, msb_first: bool) -> u8 {
    if bits == 8 {
        return row[x];
    }
    let per_byte = 8 / bits;
    let byte = row[x / per_byte];
    let slot = x % per_byte;
    let shift = if msb_first { 8 - bits * (slot + 1) } else { bits * slot };
    (byte >> shift) & ((1 << bits) - 1)
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8, ColorType::Gray | ColorType::Rgb) = (image.pixels(), image.bits(), image.color())
    else {
        return Err(unsupported(CODEC, "only 8-bit gray and RGB"));
    };
    let (w, h) = (image.width(), image.height());
    let name = b"imagia\0";
    let header_size = (HEADER + name.len()) as u32;
    let fields: [u32; 25] = [
        header_size,
        7,
        2,
        24,
        w,
        h,
        0,
        1,
        32,
        1,
        32,
        32,
        w * 4,
        4,
        0x00FF_0000,
        0x0000_FF00,
        0x0000_00FF,
        8,
        0,
        0,
        w,
        h,
        0,
        0,
        0,
    ];
    let mut out: Vec<u8> = fields.iter().flat_map(|f| f.to_be_bytes()).collect();
    out.extend_from_slice(name);
    let channels = image.channels();
    for px in samples.chunks_exact(channels) {
        let (r, g, b) = if channels == 1 {
            (px[0], px[0], px[0])
        } else {
            (px[0], px[1], px[2])
        };
        out.extend_from_slice(&[UNUSED, r, g, b]);
    }
    Ok(out)
}
