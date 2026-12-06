//! Sun raster files: 1, 8, 24 and 32 bits, uncompressed or byte-encoded RLE, optional colour map. 1-bit images are
//! 1-bit gray with 1 = white, 32-bit images drop the pad/alpha byte. Encodes 1-bit and 8-bit gray, 24-bit RGB.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "sun";
const HEADER: usize = 32;
const MAGIC: [u8; 4] = [0x59, 0xA6, 0x6A, 0x95];

fn be32(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn rle_decode(data: &[u8], wanted: usize) -> Result<Vec<u8>> {
    let truncated = || Error::corrupt(CODEC, "truncated data");
    let mut out = Vec::with_capacity(wanted);
    let mut at = 0;
    while out.len() < wanted {
        let b = *data.get(at).ok_or_else(truncated)?;
        at += 1;
        if b != 0x80 {
            out.push(b);
            continue;
        }
        let n = usize::from(*data.get(at).ok_or_else(truncated)?);
        at += 1;
        if n == 0 {
            out.push(0x80);
        } else {
            let v = *data.get(at).ok_or_else(truncated)?;
            at += 1;
            out.resize(out.len() + n + 1, v);
        }
    }
    out.truncate(wanted);
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || bytes[..4] != MAGIC {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let (w, h, depth, kind, map_type, map_len) = (
        be32(bytes, 4),
        be32(bytes, 8),
        be32(bytes, 12),
        be32(bytes, 20),
        be32(bytes, 24),
        be32(bytes, 28),
    );
    if w == 0 || h == 0 || !matches!(depth, 1 | 8 | 24 | 32) || kind > 3 && kind != 0xFFFF {
        return Err(Error::unsupported(CODEC, format!("{w}x{h}, {depth} bits, type {kind}")));
    }
    if map_type > 1 {
        return Err(Error::unsupported(CODEC, format!("colour map type {map_type}")));
    }
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let map = bytes
        .get(HEADER..HEADER + map_len)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated colour map"))?;
    let data = &bytes[HEADER + map_len..];
    let stride = (w * depth).div_ceil(16) * 2;
    let rows: std::borrow::Cow<[u8]> = if kind == 2 {
        rle_decode(data, stride * h)?.into()
    } else {
        data.get(..stride * h)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?
            .into()
    };
    let (w32, h32) = (w as u32, h as u32);
    let n = map_len / 3;
    match depth {
        1 => {
            let out = rows
                .chunks_exact(stride)
                .flat_map(|r| (0..w).map(move |x| (r[x / 8] >> (7 - x % 8)) & 1 ^ 1))
                .collect();
            Image::new(w32, h32, 1, ColorType::Gray, Pixels::U8(out))
        }
        8 if map_type == 1 && n > 0 => {
            let color = |i: u8| {
                let i = usize::from(i).min(n - 1);
                [map[i], map[n + i], map[2 * n + i]]
            };
            let gray = (0..n).all(|i| map[i] == map[n + i] && map[i] == map[2 * n + i]);
            let out = rows.chunks_exact(stride).flat_map(|r| r[..w].iter().copied());
            if gray {
                Image::from_u8(w32, h32, ColorType::Gray, out.map(|i| color(i)[0]).collect())
            } else {
                Image::from_u8(w32, h32, ColorType::Rgb, out.flat_map(color).collect())
            }
        }
        8 => {
            let mut out = vec![0u8; w * h];
            for (dst, src) in out.chunks_exact_mut(w).zip(rows.chunks_exact(stride)) {
                dst.copy_from_slice(&src[..w]);
            }
            Image::from_u8(w32, h32, ColorType::Gray, out)
        }
        _ => {
            let step = depth / 8;
            let rgb = kind == 3;
            let mut out = vec![0u8; w * h * 3];
            for (dst, src) in out.chunks_exact_mut(w * 3).zip(rows.chunks_exact(stride)) {
                for (d, p) in dst.as_chunks_mut::<3>().0.iter_mut().zip(src.chunks_exact(step)) {
                    let px = &p[step - 3..];
                    d.copy_from_slice(&if rgb {
                        [px[0], px[1], px[2]]
                    } else {
                        [px[2], px[1], px[0]]
                    });
                }
            }
            Image::from_u8(w32, h32, ColorType::Rgb, out)
        }
    }
}

fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let v = data[i];
        let mut run = 1;
        while i + run < data.len() && run < 256 && data[i + run] == v {
            run += 1;
        }
        if run >= 3 || (v == 0x80 && run >= 2) {
            out.extend_from_slice(&[0x80, (run - 1) as u8, v]);
        } else {
            for _ in 0..run {
                out.push(v);
                if v == 0x80 {
                    out.push(0);
                }
            }
        }
        i += run;
    }
    out
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, false)
}

pub(crate) fn encode_rle(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, true)
}

fn encode_with(image: &Image, rle: bool) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (depth, rows): (usize, Vec<Vec<u8>>) = match (image.color(), image.bits()) {
        (ColorType::Gray, 1) => (
            1,
            samples
                .chunks_exact(w)
                .map(|r| {
                    r.chunks(8)
                        .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &v)| a | ((v ^ 1) << (7 - i))))
                        .collect()
                })
                .collect(),
        ),
        (ColorType::Gray, 8) => (8, samples.chunks_exact(w).map(<[u8]>::to_vec).collect()),
        (ColorType::Rgb, 8) => (
            24,
            samples
                .chunks_exact(w * 3)
                .map(|r| r.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect())
                .collect(),
        ),
        (color, bits) => return Err(Error::unsupported(CODEC, format!("{color:?} with {bits} bits"))),
    };
    let stride = (w * depth).div_ceil(16) * 2;
    let mut data = Vec::with_capacity(stride * h);
    for mut row in rows {
        row.resize(stride, 0);
        data.extend_from_slice(&row);
    }
    let (kind, data) = if rle { (2, rle_encode(&data)) } else { (1, data) };
    let mut out = MAGIC.to_vec();
    for v in [w, h, depth, data.len(), kind, 0, 0] {
        out.extend_from_slice(&(v as u32).to_be_bytes());
    }
    out.extend_from_slice(&data);
    Ok(out)
}
