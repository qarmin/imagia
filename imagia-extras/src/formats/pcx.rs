//! `ZSoft` PCX: RLE, 1/2/4/8 bits per plane, 1 to 4 planes, 256-colour VGA palette. 8-bit palettes decode to gray when
//! they are gray, else to RGB; 1-bit images are 1-bit gray. Encodes 1-bit and 8-bit gray (gray palette), RGB and RGBA.

use imagia::{ColorType, CustomInfo, Error, Image, Pixels, Result};

use crate::{
    Options,
    detect::looks_like_pcx,
    support::{corrupt, unsupported},
};

const CODEC: &str = "pcx";
const HEADER: usize = 128;
/// Decoded bytes per byte of run-length data, rounded up.
const MAX_EXPANSION: usize = 32;

fn u16_at(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

fn rle_decode(bytes: &[u8], wanted: usize) -> Result<Vec<u8>> {
    let truncated = || corrupt(CODEC, "truncated data");
    // the line length of the header is not covered by the limits, but two bytes give at most 63
    if wanted / MAX_EXPANSION > bytes.len() {
        return Err(truncated());
    }
    let mut scan = Vec::with_capacity(wanted);
    let mut at = HEADER;
    while scan.len() < wanted {
        let b = *bytes.get(at).ok_or_else(truncated)?;
        at += 1;
        if b >= 0xC0 {
            let v = *bytes.get(at).ok_or_else(truncated)?;
            at += 1;
            scan.resize(scan.len() + usize::from(b & 0x3F), v);
        } else {
            scan.push(b);
        }
    }
    scan.truncate(wanted);
    Ok(scan)
}

/// The colour table of an indexed file and whether the picture it makes is gray: 256 entries behind the data of an 8-bit file (a gray ramp without them), else the 16 of the header.
fn palette_of(bytes: &[u8], bits: usize, planes: usize) -> (Vec<[u8; 3]>, bool) {
    let (palette, header_table): (Vec<[u8; 3]>, bool) = if bits == 8 && planes == 1 {
        let vga = bytes
            .len()
            .checked_sub(769)
            .filter(|&at| at >= HEADER && bytes[at] == 0x0C)
            .map(|at| &bytes[at + 1..]);
        match vga {
            Some(p) => (p.as_chunks::<3>().0.to_vec(), false),
            None => ((0..=255).map(|v| [v; 3]).collect(), false),
        }
    } else {
        (bytes[16..64].as_chunks::<3>().0.to_vec(), true)
    };
    let gray = !header_table && palette.iter().all(|c| c[0] == c[1] && c[1] == c[2]);
    (palette, gray)
}

/// Size and layout of the picture [`decode`] returns, from the header and the colour table.
pub fn info(bytes: &[u8], options: &Options) -> Result<CustomInfo> {
    if !looks_like_pcx(bytes) {
        return Err(corrupt(CODEC, "missing header"));
    }
    let bits = usize::from(bytes[3]);
    let (x0, y0, x1, y1) = (u16_at(bytes, 4), u16_at(bytes, 6), u16_at(bytes, 8), u16_at(bytes, 10));
    if x1 < x0 || y1 < y0 {
        return Err(corrupt(CODEC, "negative size"));
    }
    let (w, h) = ((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
    let planes = usize::from(bytes[65]);
    if planes == 0 || planes > 4 || u16_at(bytes, 66) * 8 < (w as usize) * bits {
        return Err(corrupt(CODEC, "bad plane layout"));
    }
    options.limits.check(w, h, 4, 1)?;
    let (bits, channels) = if bits == 8 && planes >= 3 {
        (8, planes)
    } else if bits == 1 && planes == 1 {
        (1, 1)
    } else if palette_of(bytes, bits, planes).1 {
        (8, 1)
    } else {
        (8, 3)
    };
    Ok(CustomInfo {
        width: w,
        height: h,
        bits,
        channels,
    })
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if !looks_like_pcx(bytes) {
        return Err(corrupt(CODEC, "missing header"));
    }
    let bits = usize::from(bytes[3]);
    let (x0, y0, x1, y1) = (u16_at(bytes, 4), u16_at(bytes, 6), u16_at(bytes, 8), u16_at(bytes, 10));
    if x1 < x0 || y1 < y0 {
        return Err(corrupt(CODEC, "negative size"));
    }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let planes = usize::from(bytes[65]);
    let line = u16_at(bytes, 66);
    if planes == 0 || planes > 4 || line * 8 < w * bits {
        return Err(corrupt(CODEC, "bad plane layout"));
    }
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let row_bytes = planes * line;
    let scan = rle_decode(bytes, row_bytes * h)?;
    let sample = |r: usize, p: usize, x: usize| -> u8 {
        let s = &scan[r * row_bytes + p * line..][..line];
        match bits {
            8 => s[x],
            4 => (s[x / 2] >> (4 * (1 - x % 2))) & 15,
            2 => (s[x / 4] >> (2 * (3 - x % 4))) & 3,
            _ => (s[x / 8] >> (7 - x % 8)) & 1,
        }
    };
    let (w32, h32) = (w as u32, h as u32);
    if bits == 8 && planes >= 3 {
        let color = if planes == 3 { ColorType::Rgb } else { ColorType::Rgba };
        let mut out = Vec::with_capacity(w * h * planes);
        for r in 0..h {
            for x in 0..w {
                out.extend((0..planes).map(|p| sample(r, p, x)));
            }
        }
        return Image::from_u8(w32, h32, color, out);
    }
    if bits == 1 && planes == 1 {
        let invert = bytes[16..19].iter().map(|&v| u32::from(v)).sum::<u32>()
            > bytes[19..22].iter().map(|&v| u32::from(v)).sum();
        let out = (0..h)
            .flat_map(|r| (0..w).map(move |x| (r, x)))
            .map(|(r, x)| sample(r, 0, x) ^ u8::from(invert))
            .collect();
        return Image::new(w32, h32, 1, ColorType::Gray, Pixels::U8(out));
    }
    let (palette, gray) = palette_of(bytes, bits, planes);
    let mut out = Vec::with_capacity(w * h * 3);
    for r in 0..h {
        for x in 0..w {
            let index = (0..planes).fold(0usize, |acc, p| acc | (usize::from(sample(r, p, x)) << (bits * p)));
            let c = palette.get(index).copied().unwrap_or([0; 3]);
            if gray {
                out.push(c[0]);
            } else {
                out.extend_from_slice(&c);
            }
        }
    }
    Image::from_u8(w32, h32, if gray { ColorType::Gray } else { ColorType::Rgb }, out)
}

fn rle_encode_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let v = row[i];
        let run = row[i..].iter().take(63).take_while(|&&b| b == v).count();
        if run == 1 && v < 0xC0 {
            out.push(v);
        } else {
            out.extend_from_slice(&[0xC0 | run as u8, v]);
        }
        i += run;
    }
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(unsupported(CODEC, "more than 8 bits per sample"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (planes, bits) = match (image.color(), image.bits()) {
        (ColorType::Gray, 1) => (1, 1),
        (ColorType::Gray, 8) => (1, 8),
        (ColorType::Rgb, 8) => (3, 8),
        (ColorType::Rgba, 8) => (4, 8),
        (color, bits) => return Err(unsupported(CODEC, format!("{color:?} with {bits} bits"))),
    };
    let line = if bits == 1 { w.div_ceil(16) * 2 } else { w + w % 2 };
    if w > 65535 || h > 65535 || line > 65535 {
        return Err(unsupported(CODEC, "side above 65534"));
    }
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(&[0x0A, 5, 1, bits]);
    out[8..10].copy_from_slice(&((w - 1) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((h - 1) as u16).to_le_bytes());
    out[12..16].copy_from_slice(&[72, 0, 72, 0]);
    out[65] = planes as u8;
    out[66..68].copy_from_slice(&(line as u16).to_le_bytes());
    out[68] = if planes == 1 { 2 } else { 1 };
    if bits == 1 {
        out[19..22].copy_from_slice(&[255; 3]);
    }
    let mut row = vec![0u8; line];
    for r in 0..h {
        for p in 0..planes {
            row.fill(0);
            for x in 0..w {
                let v = samples[(r * w + x) * planes + p];
                if bits == 1 {
                    row[x / 8] |= (v & 1) << (7 - x % 8);
                } else {
                    row[x] = v;
                }
            }
            rle_encode_row(&row, &mut out);
        }
    }
    if planes == 1 && bits == 8 {
        out.push(0x0C);
        out.extend((0..=255u8).flat_map(|v| [v; 3]));
    }
    Ok(out)
}

/// 8-bit indices with a 256-entry VGA palette, for gray and RGB images with at most 256 colours.
pub fn encode_palette(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || image.color().has_alpha() {
        return Err(unsupported(CODEC, "palette PCX needs 8-bit gray or RGB"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let line = w + w % 2;
    if line > 65535 || h > 65535 {
        return Err(unsupported(CODEC, "side above 65534"));
    }
    let (indices, palette) =
        crate::palette::exact(image, 256).ok_or_else(|| unsupported(CODEC, "more than 256 colours"))?;
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(&[0x0A, 5, 1, 8]);
    out[8..10].copy_from_slice(&((w - 1) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((h - 1) as u16).to_le_bytes());
    out[12..16].copy_from_slice(&[72, 0, 72, 0]);
    out[65] = 1;
    out[66..68].copy_from_slice(&(line as u16).to_le_bytes());
    out[68] = 1;
    let mut row = vec![0u8; line];
    for r in indices.chunks_exact(w) {
        row[..w].copy_from_slice(r);
        rle_encode_row(&row, &mut out);
    }
    out.push(0x0C);
    for i in 0..256 {
        out.extend_from_slice(&palette.get(i).copied().unwrap_or([0; 3]));
    }
    Ok(out)
}

pub(crate) const DCX_MAGIC: [u8; 4] = [0xB1, 0x68, 0xDE, 0x3A];

/// DCX (multi-page PCX): the magic, up to 1023 little-endian page offsets ended by 0, then the PCX files.
pub fn decode_dcx_pages(bytes: &[u8], options: &Options) -> Result<Vec<Image>> {
    if !bytes.starts_with(&DCX_MAGIC) {
        return Err(corrupt(CODEC, "missing DCX header"));
    }
    let mut pages = Vec::new();
    let mut total = 0u64;
    for slot in 0..1023 {
        let Some(entry) = bytes.get(4 + slot * 4..8 + slot * 4) else {
            return Err(corrupt(CODEC, "page table runs past the end"));
        };
        let offset = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]) as usize;
        if offset == 0 {
            break;
        }
        let page = bytes
            .get(offset..)
            .ok_or_else(|| corrupt(CODEC, "page offset past the end"))?;
        let image = decode(page, options)?;
        total += image.width() as u64 * image.height() as u64 * image.channels() as u64;
        if total > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "DCX page bytes",
                value: total,
                limit: options.limits.max_bytes,
            });
        }
        pages.push(image);
    }
    if pages.is_empty() {
        return Err(corrupt(CODEC, "no pages"));
    }
    Ok(pages)
}

pub fn decode_dcx(bytes: &[u8], options: &Options) -> Result<Image> {
    let first = bytes
        .get(4..8)
        .map(|e| u32::from_le_bytes([e[0], e[1], e[2], e[3]]) as usize)
        .filter(|&o| o != 0)
        .and_then(|o| bytes.get(o..))
        .ok_or_else(|| corrupt(CODEC, "no pages"))?;
    decode(first, options)
}

pub fn encode_dcx(images: &[&Image]) -> Result<Vec<u8>> {
    if images.is_empty() || images.len() > 1023 {
        return Err(unsupported(CODEC, "DCX holds 1 to 1023 pages"));
    }
    let pages: Vec<Vec<u8>> = images.iter().map(|image| encode(image)).collect::<Result<_>>()?;
    let mut out = DCX_MAGIC.to_vec();
    let mut at = 4 + 4 * (pages.len() + 1);
    for page in &pages {
        out.extend_from_slice(&(at as u32).to_le_bytes());
        at += page.len();
    }
    out.extend_from_slice(&[0; 4]);
    for page in &pages {
        out.extend_from_slice(page);
    }
    Ok(out)
}
