//! Truevision TGA: colour-mapped, true-colour and gray (types 1, 2, 3, plain or RLE as 9, 10, 11), 8, 15, 16, 24 and
//! 32 bits, any origin. 32-bit pixels are RGBA, 15/16-bit pixels become 8-bit RGB. Encodes uncompressed with a v2 footer.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result, prelude::*};

const CODEC: &str = "tga";
const HEADER: usize = 18;
const FOOTER: &[u8; 26] = b"\0\0\0\0\0\0\0\0TRUEVISION-XFILE.\0";

struct Header {
    id_len: usize,
    map_type: u8,
    kind: u8,
    map_first: usize,
    map_len: usize,
    map_depth: u8,
    width: usize,
    height: usize,
    depth: u8,
    descriptor: u8,
}

fn parse(b: &[u8]) -> Option<Header> {
    let h = b.get(..HEADER)?;
    let u16_at = |i: usize| usize::from(u16::from_le_bytes([h[i], h[i + 1]]));
    Some(Header {
        id_len: usize::from(h[0]),
        map_type: h[1],
        kind: h[2],
        map_first: u16_at(3),
        map_len: u16_at(5),
        map_depth: h[7],
        width: u16_at(12),
        height: u16_at(14),
        depth: h[16],
        descriptor: h[17],
    })
}

fn valid(h: &Header) -> bool {
    let depth_ok = match h.kind & 3 {
        1 => h.map_type == 1 && h.depth == 8 && matches!(h.map_depth, 15 | 16 | 24 | 32),
        2 => matches!(h.depth, 15 | 16 | 24 | 32),
        3 => matches!(h.depth, 8 | 16),
        _ => false,
    };
    matches!(h.kind, 1..=3 | 9..=11) && h.map_type <= 1 && depth_ok && h.width > 0 && h.height > 0
}

/// TGA has no magic number: a v2 footer, or a header that is consistent with the file size.
pub(crate) fn looks_like_tga(bytes: &[u8]) -> bool {
    if bytes.ends_with(FOOTER) {
        return parse(bytes).is_some_and(|h| valid(&h));
    }
    let Some(h) = parse(bytes) else { return false };
    if !valid(&h) || h.descriptor & 0xC0 != 0 {
        return false;
    }
    let map_bytes = if h.map_type == 1 {
        h.map_len * usize::from(h.map_depth).div_ceil(8)
    } else {
        0
    };
    let start = HEADER + h.id_len + map_bytes;
    let pixel_bytes = usize::from(h.depth).div_ceil(8);
    if h.kind < 8 {
        bytes.len() as u64 >= start as u64 + h.width as u64 * h.height as u64 * pixel_bytes as u64
    } else {
        bytes.len() > start
    }
}

fn expand_5bit(v: u16) -> u8 {
    let v = (v & 31) as u8;
    (v << 3) | (v >> 2)
}

fn unpack(depth: u8, p: &[u8]) -> [u8; 4] {
    match depth {
        15 | 16 => {
            let v = u16::from_le_bytes([p[0], p[1]]);
            [expand_5bit(v >> 10), expand_5bit(v >> 5), expand_5bit(v), 255]
        }
        24 => [p[2], p[1], p[0], 255],
        32 => [p[2], p[1], p[0], p[3]],
        _ => [p[0], p[0], p[0], 255],
    }
}

fn read_pixels(
    data: &[u8],
    count: usize,
    bytes_per_pixel: usize,
    rle: bool,
    partial: bool,
) -> Result<(Vec<u8>, usize)> {
    let total = count * bytes_per_pixel;
    let truncated = || Error::corrupt(CODEC, "truncated pixel data").with_kind(crate::ErrorKind::Truncated);
    if !rle {
        return match data.get(..total) {
            Some(raw) => Ok((raw.to_vec(), count)),
            None if partial => {
                let mut out = data[..data.len() / bytes_per_pixel * bytes_per_pixel].to_vec();
                let read = out.len() / bytes_per_pixel;
                out.resize(total, 0);
                Ok((out, read))
            }
            None => Err(truncated()),
        };
    }
    let mut out = Vec::with_capacity(total);
    let mut pos = 0;
    while out.len() < total {
        let Some(&packet) = data.get(pos) else {
            if partial {
                break;
            }
            return Err(truncated());
        };
        pos += 1;
        let n = usize::from(packet & 0x7F) + 1;
        if packet & 0x80 != 0 {
            let Some(p) = data.get(pos..pos + bytes_per_pixel) else {
                if partial {
                    break;
                }
                return Err(truncated());
            };
            pos += bytes_per_pixel;
            for _ in 0..n {
                out.extend_from_slice(p);
            }
        } else {
            let wanted = n * bytes_per_pixel;
            match data.get(pos..pos + wanted) {
                Some(raw) => out.extend_from_slice(raw),
                None if partial => {
                    let have = (data.len() - pos) / bytes_per_pixel * bytes_per_pixel;
                    out.extend_from_slice(&data[pos..pos + have]);
                    break;
                }
                None => return Err(truncated()),
            }
            pos += wanted;
        }
    }
    let read = (out.len() / bytes_per_pixel).min(count);
    out.resize(total, 0);
    Ok((out, read))
}

/// Pixel data ends where the type and size say, then comes nothing or a v2 footer whose extension and developer offsets lie between the pixel data and the footer.
pub(crate) fn strict(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| Error::corrupt(CODEC, m);
    let h = parse(bytes)
        .filter(valid)
        .ok_or_else(|| bad("bad header").with_kind(crate::ErrorKind::BadHeader))?;
    let map_bytes = if h.map_type == 1 {
        h.map_len * usize::from(h.map_depth).div_ceil(8)
    } else {
        0
    };
    let start = HEADER + h.id_len + map_bytes;
    let bytes_per_pixel = usize::from(h.depth).div_ceil(8);
    let total = h.width * h.height * bytes_per_pixel;
    let mut end = start;
    if h.kind >= 8 {
        let mut produced = 0;
        while produced < total {
            let packet = *bytes
                .get(end)
                .ok_or_else(|| bad("truncated pixel data").with_kind(crate::ErrorKind::Truncated))?;
            let n = usize::from(packet & 0x7F) + 1;
            end += 1 + if packet & 0x80 != 0 {
                bytes_per_pixel
            } else {
                n * bytes_per_pixel
            };
            produced += n * bytes_per_pixel;
        }
        if produced != total {
            return Err(bad("RLE packet runs past the image"));
        }
    } else {
        end += total;
    }
    if end > bytes.len() {
        return Err(bad("truncated pixel data").with_kind(crate::ErrorKind::Truncated));
    }
    let footer_at = bytes.len().checked_sub(FOOTER.len()).filter(|&at| at >= end);
    let footer = footer_at.filter(|&at| bytes[at + 8..] == FOOTER[8..]);
    let Some(footer_at) = footer else {
        return if end == bytes.len() {
            Ok(())
        } else {
            Err(bad("data after the pixel data"))
        };
    };
    let offset = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
    let mut first = footer_at;
    for at in [footer_at, footer_at + 4] {
        let o = offset(at);
        if o != 0 {
            if o < end || o >= footer_at {
                return Err(bad("extension or developer area outside the file").with_kind(crate::ErrorKind::Truncated));
            }
            first = first.min(o);
        }
    }
    if first == end {
        Ok(())
    } else {
        Err(bad("data between the pixel data and the footer"))
    }
}

fn parse_supported(bytes: &[u8]) -> Result<Header> {
    let h =
        parse(bytes).ok_or_else(|| Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader))?;
    if !valid(&h) {
        return Err(Error::unsupported(
            CODEC,
            format!("image type {} with {} bits", h.kind, h.depth),
        ));
    }
    Ok(h)
}

impl Header {
    fn indexed(&self) -> bool {
        self.kind & 3 == 1
    }

    fn gray(&self) -> bool {
        self.kind & 3 == 3
    }

    fn color(&self) -> ColorType {
        let alpha = self.depth == 32 || (self.indexed() && self.map_depth == 32) || (self.gray() && self.depth == 16);
        match (self.gray(), alpha) {
            (true, true) => ColorType::GrayAlpha,
            (true, false) => ColorType::Gray,
            (false, true) => ColorType::Rgba,
            (false, false) => ColorType::Rgb,
        }
    }
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let h = parse_supported(bytes)?;
    Ok(crate::Info {
        format: crate::Format::Tga,
        width: h.width as u32,
        height: h.height as u32,
        bits: 8,
        channels: h.color().channels(),
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let h = parse_supported(bytes)?;
    options.limits.check(h.width as u32, h.height as u32, 4, 1)?;
    let (w, ht) = (h.width, h.height);
    let map_entry = usize::from(h.map_depth).div_ceil(8);
    let map_start = HEADER + h.id_len;
    let map_bytes = if h.map_type == 1 { h.map_len * map_entry } else { 0 };
    let map = bytes
        .get(map_start..map_start + map_bytes)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated colour map").with_kind(crate::ErrorKind::Truncated))?;
    let data = &bytes[map_start + map_bytes..];
    let bytes_per_pixel = usize::from(h.depth).div_ceil(8);
    let (raw, read) = read_pixels(data, w * ht, bytes_per_pixel, h.kind >= 8, options.partial)?;
    if options.partial && read < w * ht {
        if h.descriptor & 0x20 != 0 {
            crate::report::record_rows(read / w.max(1), ht);
        } else {
            crate::report::record_rows_from_bottom(read / w.max(1), ht);
        }
    }
    let (indexed, gray) = (h.indexed(), h.gray());
    let rgba_of = |p: &[u8]| -> [u8; 4] {
        if indexed {
            let i = usize::from(p[0]).wrapping_sub(h.map_first);
            i.checked_mul(map_entry)
                .and_then(|start| map.get(start..start.checked_add(map_entry)?))
                .map_or([0, 0, 0, 255], |e| unpack(h.map_depth, e))
        } else {
            unpack(h.depth, p)
        }
    };
    let color = h.color();
    let (alpha, channels) = (color.has_alpha(), color.channels());
    let top_down = h.descriptor & 0x20 != 0;
    let right_to_left = h.descriptor & 0x10 != 0;
    let mut out = vec![0u8; w * ht * channels];
    for (r, row) in raw.chunks_exact(w * bytes_per_pixel).enumerate() {
        let dst_row = if top_down { r } else { ht - 1 - r };
        let dst = &mut out[dst_row * w * channels..][..w * channels];
        for (x, p) in row.chunks_exact(bytes_per_pixel).enumerate() {
            let dx = if right_to_left { w - 1 - x } else { x };
            let d = &mut dst[dx * channels..][..channels];
            if gray {
                d[0] = p[0];
                if alpha {
                    d[1] = p[1];
                }
            } else {
                d.copy_from_slice(&rgba_of(p)[..channels]);
            }
        }
    }
    Image::from_u8(w as u32, ht as u32, color, out)
}

fn rle_encode_row(row: &[u8], bytes_per_pixel: usize, out: &mut Vec<u8>) {
    let pixels: Vec<&[u8]> = row.chunks_exact(bytes_per_pixel).collect();
    let mut i = 0;
    while i < pixels.len() {
        let mut run = 1;
        while i + run < pixels.len() && run < 128 && pixels[i + run] == pixels[i] {
            run += 1;
        }
        if run > 1 {
            out.push(0x80 | (run - 1) as u8);
            out.extend_from_slice(pixels[i]);
            i += run;
            continue;
        }
        let start = i;
        i += 1;
        while i < pixels.len() && i - start < 128 && !(i + 1 < pixels.len() && pixels[i] == pixels[i + 1]) {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        for p in &pixels[start..i] {
            out.extend_from_slice(p);
        }
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, false)
}

pub(crate) fn encode_rle(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, true)
}

fn encode_with(image: &Image, rle: bool) -> Result<Vec<u8>> {
    let crate::Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width(), image.height());
    if w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "side above 65535"));
    }
    let (kind, depth, alpha_bits) = match image.color() {
        ColorType::Gray => (3, 8, 0),
        ColorType::GrayAlpha => (3, 16, 8),
        ColorType::Rgb => (2, 24, 0),
        ColorType::Rgba | ColorType::Cmyk => (2, 32, 8),
    };
    let mut out = vec![0, 0, if rle { kind + 8 } else { kind }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[depth, 0x20 | alpha_bits]);
    let pixels: Vec<u8> = match image.color() {
        ColorType::Gray | ColorType::GrayAlpha => samples.clone(),
        ColorType::Rgb => samples
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect(),
        ColorType::Rgba | ColorType::Cmyk => samples
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect(),
    };
    if rle {
        let bytes_per_pixel = usize::from(depth / 8);
        for row in pixels.chunks_exact(w as usize * bytes_per_pixel) {
            rle_encode_row(row, bytes_per_pixel, &mut out);
        }
    } else {
        out.extend_from_slice(&pixels);
    }
    out.extend_from_slice(FOOTER);
    Ok(out)
}

/// Colour-mapped (type 1, or 9 when `rle`) with a 24-bit colour map, for gray and RGB images with at most 256 colours.
pub(crate) fn encode_palette(image: &Image, rle: bool) -> Result<Vec<u8>> {
    if image.bits() != 8 || image.color().has_alpha() {
        return Err(Error::unsupported(CODEC, "palette TGA needs 8-bit gray or RGB"));
    }
    let (w, h) = (image.width(), image.height());
    if w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "side above 65535"));
    }
    let (indices, palette) =
        super::palette::exact(image, 256).ok_or_else(|| Error::unsupported(CODEC, "more than 256 colours"))?;
    let mut out = vec![0, 1, if rle { 9 } else { 1 }, 0, 0];
    out.extend_from_slice(&(palette.len() as u16).to_le_bytes());
    out.extend_from_slice(&[24, 0, 0, 0, 0]);
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[8, 0x20]);
    for c in &palette {
        out.extend_from_slice(&[c[2], c[1], c[0]]);
    }
    if rle {
        for row in indices.chunks_exact(w as usize) {
            rle_encode_row(row, 1, &mut out);
        }
    } else {
        out.extend_from_slice(&indices);
    }
    out.extend_from_slice(FOOTER);
    Ok(out)
}
