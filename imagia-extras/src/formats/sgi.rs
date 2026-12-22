//! SGI image files (.sgi, .rgb, .bw): verbatim or RLE, 8 and 16 bits, 1 to 4 channels. Always encodes RLE.

use imagia::{ColorType, CustomInfo, Image, Result};

use crate::{
    Options,
    detect::looks_like_sgi,
    support::{corrupt, unsupported},
};

const CODEC: &str = "sgi";
const HEADER: usize = 512;

fn be16(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([b[at], b[at + 1]]))
}

fn be32(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// Width, height, channels and bytes per channel of the header, checked against the limits.
fn header(bytes: &[u8], options: &Options) -> Result<(usize, usize, usize, usize)> {
    if !looks_like_sgi(bytes) {
        return Err(corrupt(CODEC, "missing header"));
    }
    let bpc = usize::from(bytes[3]);
    let dimension = be16(bytes, 4);
    let (w, mut h, mut z) = (be16(bytes, 6), be16(bytes, 8), be16(bytes, 10));
    if dimension == 1 {
        h = 1;
    }
    if dimension < 3 {
        z = 1;
    }
    if w == 0 || h == 0 || !(1..=4).contains(&z) {
        return Err(corrupt(CODEC, format!("size {w}x{h}x{z}")));
    }
    options.limits.check(w as u32, h as u32, z, bpc)?;
    Ok((w, h, z, bpc))
}

/// Size and layout of the picture [`decode`] returns, from the header.
pub fn info(bytes: &[u8], options: &Options) -> Result<CustomInfo> {
    let (w, h, z, bpc) = header(bytes, options)?;
    Ok(CustomInfo {
        width: w as u32,
        height: h as u32,
        bits: if bpc == 2 { 16 } else { 8 },
        channels: z,
    })
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let (w, h, z, bpc) = header(bytes, options)?;
    let rle = bytes[2] == 1;
    let truncated = || corrupt(CODEC, "truncated data");
    let mut planes = vec![0u8; w * h * z * bpc];
    for c in 0..z {
        for y in 0..h {
            let dst = &mut planes[(c * h + y) * w * bpc..][..w * bpc];
            if !rle {
                let at = HEADER + (c * h + y) * w * bpc;
                dst.copy_from_slice(bytes.get(at..at + w * bpc).ok_or_else(truncated)?);
                continue;
            }
            let table = HEADER + 4 * (c * h + y);
            let start = be32(bytes.get(table..table + 4).ok_or_else(truncated)?, 0);
            let data = bytes.get(start..).ok_or_else(truncated)?;
            let (mut at, mut x) = (0, 0);
            while x < w {
                let head = if bpc == 2 {
                    be16(data.get(at..at + 2).ok_or_else(truncated)?, 0)
                } else {
                    usize::from(*data.get(at).ok_or_else(truncated)?)
                };
                at += bpc;
                let n = head & 0x7F;
                if n == 0 {
                    break;
                }
                let n = n.min(w - x);
                if head & 0x80 != 0 {
                    let src = data.get(at..at + n * bpc).ok_or_else(truncated)?;
                    dst[x * bpc..(x + n) * bpc].copy_from_slice(src);
                    at += n * bpc;
                } else {
                    let v = data.get(at..at + bpc).ok_or_else(truncated)?;
                    for k in 0..n {
                        dst[(x + k) * bpc..(x + k + 1) * bpc].copy_from_slice(v);
                    }
                    at += bpc;
                }
                x += n;
            }
        }
    }
    let color = match z {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    // planes are stored per channel and rows bottom-up
    let at = |c: usize, y: usize, x: usize| (c * h + (h - 1 - y)) * w + x;
    if bpc == 1 {
        let out = (0..h)
            .flat_map(|y| (0..w).flat_map(move |x| (0..z).map(move |c| (c, y, x))))
            .map(|(c, y, x)| planes[at(c, y, x)])
            .collect();
        Image::from_u8(w as u32, h as u32, color, out)
    } else {
        let out = (0..h)
            .flat_map(|y| (0..w).flat_map(move |x| (0..z).map(move |c| (c, y, x))))
            .map(|(c, y, x)| be16(&planes, at(c, y, x) * 2) as u16)
            .collect();
        Image::from_u16(w as u32, h as u32, 16, color, out)
    }
}

fn encode_row(row: &[u16], bpc: usize, out: &mut Vec<u8>) {
    let put = |v: u16, out: &mut Vec<u8>| {
        if bpc == 2 {
            out.extend_from_slice(&v.to_be_bytes());
        } else {
            out.push(v as u8);
        }
    };
    let mut i = 0;
    while i < row.len() {
        let run = row[i..].iter().take(127).take_while(|&&v| v == row[i]).count();
        if run >= 3 {
            put(run as u16, out);
            put(row[i], out);
            i += run;
            continue;
        }
        let mut end = i + run;
        while end < row.len()
            && end - i < 127
            && !(end + 2 < row.len() && row[end] == row[end + 1] && row[end] == row[end + 2])
        {
            end += 1;
        }
        put(0x80 | (end - i) as u16, out);
        row[i..end].iter().for_each(|&v| put(v, out));
        i = end;
    }
    put(0, out);
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 && image.bits() != 16 {
        return Err(unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let bpc = if image.bits() == 8 { 1 } else { 2 };
    let (w, h, z) = (image.width() as usize, image.height() as usize, image.channels());
    if w > 65535 || h > 65535 {
        return Err(unsupported(CODEC, "side above 65535"));
    }
    let samples = image.samples_u16();
    let mut rows = Vec::with_capacity(h * z);
    let mut data = Vec::new();
    for c in 0..z {
        for y in (0..h).rev() {
            let row: Vec<u16> = (0..w).map(|x| samples[(y * w + x) * z + c]).collect();
            let start = data.len();
            encode_row(&row, bpc, &mut data);
            rows.push((start, data.len() - start));
        }
    }
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(&[0x01, 0xDA, 1, bpc as u8]);
    out[4..6].copy_from_slice(&(if z == 1 { 2u16 } else { 3 }).to_be_bytes());
    out[6..8].copy_from_slice(&(w as u16).to_be_bytes());
    out[8..10].copy_from_slice(&(h as u16).to_be_bytes());
    out[10..12].copy_from_slice(&(z as u16).to_be_bytes());
    out[16..20].copy_from_slice(&(if bpc == 1 { 255u32 } else { 65535 }).to_be_bytes());
    let base = HEADER + rows.len() * 8;
    out.extend(
        rows.iter()
            .flat_map(|&(start, _)| ((base + start) as u32).to_be_bytes()),
    );
    out.extend(rows.iter().flat_map(|&(_, len)| (len as u32).to_be_bytes()));
    out.extend_from_slice(&data);
    Ok(out)
}
