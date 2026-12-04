//! IFF ILBM and PBM (Amiga, Deluxe Paint): 1-8 bitplanes with a colour map, 24 and 32 planes as RGB and RGBA, an optional
//! mask plane or transparent colour, ByteRun1 compression, extra-half-brite palettes, HAM6 and HAM8. Writes 8 planes
//! with a gray map for gray images and 24 or 32 planes for colour.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "ilbm";
const CAMG_HAM: u32 = 0x800;
const CAMG_EHB: u32 = 0x80;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

struct Header {
    width: usize,
    height: usize,
    planes: usize,
    masking: u8,
    compression: u8,
    transparent: u16,
}

fn chunks(form: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 4;
    while let Some(head) = form.get(at..at + 8) {
        let len = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let Some(body) = form.get(at + 8..(at + 8).saturating_add(len)) else {
            let tail = &form[at + 8..];
            out.push(([head[0], head[1], head[2], head[3]], tail));
            break;
        };
        out.push(([head[0], head[1], head[2], head[3]], body));
        at += 8 + len + (len & 1);
    }
    out
}

fn unpack_row(data: &[u8], at: &mut usize, compression: u8, out: &mut [u8]) -> Result<()> {
    let truncated = || corrupt("truncated body");
    if compression == 0 {
        out.copy_from_slice(data.get(*at..*at + out.len()).ok_or_else(truncated)?);
        *at += out.len();
        return Ok(());
    }
    let mut filled = 0;
    while filled < out.len() {
        let n = *data.get(*at).ok_or_else(truncated)? as i8;
        *at += 1;
        match n {
            0..=127 => {
                let count = n as usize + 1;
                let src = data.get(*at..*at + count).ok_or_else(truncated)?;
                *at += count;
                let take = count.min(out.len() - filled);
                out[filled..filled + take].copy_from_slice(&src[..take]);
                filled += take;
            }
            -127..=-1 => {
                let count = 1 - n as isize;
                let value = *data.get(*at).ok_or_else(truncated)?;
                *at += 1;
                let take = (count as usize).min(out.len() - filled);
                out[filled..filled + take].fill(value);
                filled += take;
            }
            -128 => {}
        }
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < 12 || &bytes[..4] != b"FORM" {
        return Err(corrupt("missing FORM header"));
    }
    let chunky = &bytes[8..12] == b"PBM ";
    if !chunky && &bytes[8..12] != b"ILBM" {
        return Err(corrupt("not an ILBM or PBM form"));
    }
    let list = chunks(&bytes[8..]);
    let find = |id: &[u8; 4]| list.iter().find(|c| &c.0 == id).map(|c| c.1);
    let bmhd = find(b"BMHD")
        .filter(|b| b.len() >= 20)
        .ok_or_else(|| corrupt("no BMHD chunk"))?;
    let header = Header {
        width: usize::from(u16::from_be_bytes([bmhd[0], bmhd[1]])),
        height: usize::from(u16::from_be_bytes([bmhd[2], bmhd[3]])),
        planes: usize::from(bmhd[8]),
        masking: bmhd[9],
        compression: bmhd[10],
        transparent: u16::from_be_bytes([bmhd[12], bmhd[13]]),
    };
    let (w, h, planes) = (header.width, header.height, header.planes);
    if w == 0 || h == 0 || planes == 0 || planes > 32 || header.compression > 1 || header.masking > 2 {
        return Err(Error::unsupported(CODEC, "header parameters"));
    }
    if chunky && planes != 8 {
        return Err(Error::unsupported(CODEC, "PBM with other than 8 planes"));
    }
    if matches!(planes, 9..=23 | 25..=31) {
        return Err(Error::unsupported(CODEC, format!("{planes} planes")));
    }
    let camg = find(b"CAMG")
        .filter(|c| c.len() >= 4)
        .map_or(0, |c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
    let ham = camg & CAMG_HAM != 0 && matches!(planes, 6 | 8) && !chunky;
    if camg & CAMG_HAM != 0 && planes <= 8 && !ham {
        return Err(Error::unsupported(CODEC, format!("HAM with {planes} planes")));
    }
    let mask_plane = header.masking == 1 && !chunky;
    let truecolor = planes >= 24;
    let out_channels = if !ham && (planes == 32 || mask_plane || (header.masking == 2 && !truecolor)) {
        4
    } else {
        3
    };
    options.limits.check(w as u32, h as u32, out_channels, 1)?;
    let body = find(b"BODY").ok_or_else(|| corrupt("no BODY chunk"))?;
    let row_bytes = w.div_ceil(16) * 2;
    let stored_planes = planes + usize::from(mask_plane);

    let mut palette: Vec<[u8; 3]> = find(b"CMAP").map(|c| c.as_chunks::<3>().0.to_vec()).unwrap_or_default();
    if !palette.is_empty() && palette.iter().flatten().all(|c| c & 0x0F == 0) {
        for c in palette.iter_mut().flatten() {
            *c |= *c >> 4;
        }
    }
    if camg & CAMG_EHB != 0 && planes == 6 && palette.len() >= 32 {
        palette.truncate(32);
        let halves: Vec<[u8; 3]> = palette.iter().map(|c| c.map(|v| v >> 1)).collect();
        palette.extend(halves);
    }
    let colors = 1usize << planes.min(8);
    if !truecolor && palette.is_empty() {
        palette = (0..colors)
            .map(|i| [(i * 255 / (colors - 1).max(1)) as u8; 3])
            .collect();
    }

    let mut at = 0;
    let mut out = Vec::with_capacity(w * h * out_channels);
    let mut plane_rows = vec![0u8; stored_planes.max(1) * row_bytes];
    let mut chunky_row = vec![0u8; row_bytes.max(w + (w & 1))];
    let bit = |row: &[u8], x: usize| (row[x / 8] >> (7 - x % 8)) & 1;
    for _ in 0..h {
        if chunky {
            let len = w + (w & 1);
            unpack_row(body, &mut at, header.compression, &mut chunky_row[..len])?;
        } else {
            for p in 0..stored_planes {
                unpack_row(
                    body,
                    &mut at,
                    header.compression,
                    &mut plane_rows[p * row_bytes..(p + 1) * row_bytes],
                )?;
            }
        }
        let mut held = palette.first().copied().unwrap_or([0; 3]);
        for x in 0..w {
            let plane_bit = |p: usize| bit(&plane_rows[p * row_bytes..(p + 1) * row_bytes], x);
            if truecolor {
                let channel = |first: usize| (0..8).fold(0u8, |acc, b| acc | plane_bit(first + b) << b);
                out.extend_from_slice(&[channel(0), channel(8), channel(16)]);
                if planes == 32 {
                    out.push(channel(24));
                } else if mask_plane {
                    out.push(plane_bit(planes) * 255);
                }
                continue;
            }
            let index = if chunky {
                usize::from(chunky_row[x])
            } else {
                (0..planes).fold(0usize, |acc, p| acc | usize::from(plane_bit(p)) << p)
            };
            if ham {
                let value_bits = planes - 2;
                let value = index & ((1 << value_bits) - 1);
                let level = if value_bits == 4 {
                    value << 4 | value
                } else {
                    value << 2 | value >> 4
                } as u8;
                match index >> value_bits {
                    0 => held = palette.get(value).copied().unwrap_or([0; 3]),
                    1 => held[2] = level,
                    2 => held[0] = level,
                    _ => held[1] = level,
                }
                out.extend_from_slice(&held);
                continue;
            }
            let color = palette.get(index).copied().unwrap_or([0; 3]);
            out.extend_from_slice(&color);
            if mask_plane {
                out.push(if plane_bit(planes) == 1 { 255 } else { 0 });
            } else if out_channels == 4 {
                out.push(if index == usize::from(header.transparent) {
                    0
                } else {
                    255
                });
            }
        }
    }
    let color = if out_channels == 4 {
        ColorType::Rgba
    } else {
        ColorType::Rgb
    };
    let image = Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))?;
    if !truecolor && !ham && image.color() == ColorType::Rgb && palette.iter().all(|c| c[0] == c[1] && c[1] == c[2]) {
        return Ok(image.to_color(ColorType::Gray));
    }
    Ok(image)
}

fn byte_run1(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let run = row[i..].iter().take(128).take_while(|&&v| v == row[i]).count();
        if run >= 3 {
            out.push((1 - run as i16) as i8 as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        i += run;
        while i < row.len() && i - start < 128 {
            let next = row[i..].iter().take(3).take_while(|&&v| v == row[i]).count();
            if next >= 3 {
                break;
            }
            i += 1;
        }
        let end = i.min(start + 128);
        out.push((end - start - 1) as u8);
        out.extend_from_slice(&row[start..end]);
        i = end;
    }
}

fn chunk(out: &mut Vec<u8>, id: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&id);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "side above 65535"));
    }
    let gray = matches!(image.color(), ColorType::Gray);
    let alpha = image.color().has_alpha();
    let flat = match image.color() {
        ColorType::GrayAlpha => image.to_color(ColorType::Rgba),
        _ => image.clone(),
    };
    let samples = flat.as_u8().unwrap_or_default();
    let channels = flat.channels();
    let planes = if gray {
        8
    } else if alpha {
        32
    } else {
        24
    };
    let row_bytes = w.div_ceil(16) * 2;
    let mut body = Vec::new();
    let mut plane = vec![0u8; row_bytes];
    for row in samples.chunks_exact(w * channels) {
        for p in 0..planes {
            let (channel, bit) = (p / 8, p % 8);
            plane.fill(0);
            for (x, px) in row.chunks_exact(channels).enumerate() {
                plane[x / 8] |= ((px[channel] >> bit) & 1) << (7 - x % 8);
            }
            byte_run1(&plane, &mut body);
        }
    }
    let mut bmhd = Vec::with_capacity(20);
    bmhd.extend_from_slice(&(w as u16).to_be_bytes());
    bmhd.extend_from_slice(&(h as u16).to_be_bytes());
    bmhd.extend_from_slice(&[0; 4]);
    bmhd.extend_from_slice(&[planes as u8, 0, 1, 0, 0, 0, 1, 1]);
    bmhd.extend_from_slice(&(w as u16).to_be_bytes());
    bmhd.extend_from_slice(&(h as u16).to_be_bytes());
    let mut form = b"ILBM".to_vec();
    chunk(&mut form, *b"BMHD", &bmhd);
    if gray {
        let cmap: Vec<u8> = (0..=255u8).flat_map(|v| [v, v, v]).collect();
        chunk(&mut form, *b"CMAP", &cmap);
    }
    chunk(&mut form, *b"BODY", &body);
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&(form.len() as u32).to_be_bytes());
    out.extend_from_slice(&form);
    Ok(out)
}
