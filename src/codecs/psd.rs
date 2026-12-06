//! Photoshop PSD and PSB: the flattened composite (merged image data), raw, PackBits or ZIP (with and without prediction), 8 and
//! 16 bits, gray, RGB, indexed and CMYK (converted to RGB). Layers are skipped, Lab is refused. The encoder writes the
//! merged image only (PackBits or raw).

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "psd";

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .b
            .get(
                self.at
                    ..self
                        .at
                        .checked_add(n)
                        .ok_or_else(|| Error::corrupt(CODEC, "length overflows"))?,
            )
            .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
        self.at += n;
        Ok(s)
    }

    fn u16(&mut self) -> Result<usize> {
        let s = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([s[0], s[1]])))
    }

    fn u32(&mut self) -> Result<usize> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
}

fn packbits(src: &[u8], out: &mut Vec<u8>, wanted: usize) -> Result<()> {
    let start = out.len();
    let mut at = 0;
    while out.len() - start < wanted {
        let n = *src.get(at).ok_or_else(|| Error::corrupt(CODEC, "truncated row"))? as i8;
        at += 1;
        if n >= 0 {
            let run = src
                .get(at..at + n as usize + 1)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row"))?;
            out.extend_from_slice(run);
            at += n as usize + 1;
        } else if n != -128 {
            let v = *src.get(at).ok_or_else(|| Error::corrupt(CODEC, "truncated row"))?;
            at += 1;
            out.resize(out.len() + (1 - i16::from(n)) as usize, v);
        }
    }
    out.truncate(start + wanted);
    Ok(())
}

/// ZIP with prediction: every row holds differences to the sample on its left (bytes for 8 bits, big-endian words for 16).
fn undo_prediction(planes: &mut [u8], width: usize, bps: usize) {
    for row in planes.chunks_exact_mut(width * bps) {
        if bps == 1 {
            for i in 1..width {
                row[i] = row[i].wrapping_add(row[i - 1]);
            }
        } else {
            for i in 1..width {
                let sum = u16::from_be_bytes([row[2 * i], row[2 * i + 1]])
                    .wrapping_add(u16::from_be_bytes([row[2 * i - 2], row[2 * i - 1]]));
                row[2 * i..2 * i + 2].copy_from_slice(&sum.to_be_bytes());
            }
        }
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut r = Reader { b: bytes, at: 0 };
    if r.take(4)? != b"8BPS" {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let version = r.u16()?;
    r.take(6)?;
    let (channels, h, w, depth, mode) = (r.u16()?, r.u32()?, r.u32()?, r.u16()?, r.u16()?);
    if !(1..=2).contains(&version) || w == 0 || h == 0 || channels == 0 || channels > 56 {
        return Err(Error::corrupt(CODEC, "bad header"));
    }
    if !matches!(depth, 8 | 16) || !matches!(mode, 1 | 2 | 3 | 4 | 8) {
        return Err(Error::unsupported(
            CODEC,
            format!("{depth}-bit samples in colour mode {mode}"),
        ));
    }
    options.limits.check(w as u32, h as u32, 4, 2)?;
    let mode_len = r.u32()?;
    let palette = r.take(mode_len)?;
    let resources = r.u32()?;
    r.take(resources)?;
    let layers = if version == 2 {
        let hi = r.u32()?;
        let lo = r.u32()?;
        (hi << 32) | lo
    } else {
        r.u32()?
    };
    r.take(layers)?;
    let compression = r.u16()?;
    let bps = depth / 8;
    let plane_len = w * h * bps;
    let mut planes = Vec::with_capacity(plane_len * channels.min(5));
    let mut used = match mode {
        1 | 2 | 8 => channels.min(2 - usize::from(mode == 2)),
        3 => channels.min(4),
        _ => channels.min(5),
    };
    match compression {
        0 => {
            let available = bytes.len().saturating_sub(r.at) / plane_len.max(1);
            used = used.min(available.max(1));
            let data = r.take(plane_len * used)?;
            planes.extend_from_slice(data);
        }
        1 => {
            let counts: Vec<usize> = (0..channels * h)
                .map(|_| if version == 2 { r.u32() } else { r.u16() })
                .collect::<Result<_>>()?;
            for c in 0..used {
                for y in 0..h {
                    let skip: usize = counts[..c * h + y].iter().sum();
                    let start = r.at + skip;
                    let row = bytes
                        .get(start..start + counts[c * h + y])
                        .ok_or_else(|| Error::corrupt(CODEC, "truncated row"))?;
                    packbits(row, &mut planes, w * bps)?;
                }
            }
        }
        2 | 3 => {
            let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes[r.at..], plane_len * channels)
                .map_err(|e| Error::corrupt(CODEC, format!("zlib: {e:?}")))?;
            if raw.len() < plane_len * used {
                return Err(Error::corrupt(CODEC, "short ZIP data"));
            }
            planes.extend_from_slice(&raw[..plane_len * used]);
            if compression == 3 {
                undo_prediction(&mut planes, w, bps);
            }
        }
        other => return Err(Error::unsupported(CODEC, format!("compression {other}"))),
    }
    let sample = |c: usize, i: usize| -> u16 {
        let at = (c * h * w + i) * bps;
        if bps == 1 {
            u16::from(planes[at])
        } else {
            u16::from_be_bytes([planes[at], planes[at + 1]])
        }
    };
    let max = if bps == 1 { 255u32 } else { 65535 };
    let (w32, h32, bits) = (w as u32, h as u32, depth as u8);
    let pixels = w * h;
    let (color, out): (ColorType, Vec<u16>) = match (mode, used) {
        (1 | 8, 1) => (ColorType::Gray, (0..pixels).map(|i| sample(0, i)).collect()),
        (1 | 8, _) => (
            ColorType::GrayAlpha,
            (0..pixels).flat_map(|i| [sample(0, i), sample(1, i)]).collect(),
        ),
        (2, _) => {
            if palette.len() < 768 || bps != 1 {
                return Err(Error::corrupt(CODEC, "missing palette"));
            }
            let rgb = (0..pixels).flat_map(|i| {
                let v = usize::from(sample(0, i));
                [
                    u16::from(palette[v]),
                    u16::from(palette[256 + v]),
                    u16::from(palette[512 + v]),
                ]
            });
            (ColorType::Rgb, rgb.collect())
        }
        (3, 3) => (
            ColorType::Rgb,
            (0..pixels)
                .flat_map(|i| [sample(0, i), sample(1, i), sample(2, i)])
                .collect(),
        ),
        (3, _) if used >= 4 => (
            ColorType::Rgba,
            (0..pixels)
                .flat_map(|i| [sample(0, i), sample(1, i), sample(2, i), sample(3, i)])
                .collect(),
        ),
        (4, _) => {
            // Photoshop stores CMYK inverted: 255 means no ink
            let rgb = (0..pixels).flat_map(|i| {
                let k = u32::from(sample(3, i));
                [0, 1, 2].map(|c| (u32::from(sample(c, i)) * k / max) as u16)
            });
            (ColorType::Rgb, rgb.collect())
        }
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("{channels} channels in colour mode {mode}"),
            ));
        }
    };
    if bits == 8 {
        Image::from_u8(w32, h32, color, out.iter().map(|&v| v as u8).collect())
    } else {
        Image::from_u16(w32, h32, 16, color, out)
    }
}

fn packbits_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 && !(i + 1 < row.len() && row[i] == row[i + 1]) {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
}

/// Version 1 file with the merged image as PackBits planes; gray (mode 1) or RGB (mode 3), alpha as an extra channel.
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 30000 || h > 30000 {
        return Err(Error::unsupported(
            CODEC,
            "PSD sides are limited to 30000 pixels (use PSB)",
        ));
    }
    let bps = match image.bits() {
        8 => 1,
        16 => 2,
        bits => return Err(Error::unsupported(CODEC, format!("{bits}-bit samples"))),
    };
    let channels = image.channels();
    let mode: u16 = if image.color().is_gray() { 1 } else { 3 };
    let interleaved: Vec<u8> = match image.pixels() {
        crate::Pixels::U8(v) => v.clone(),
        crate::Pixels::U16(v) => v.iter().flat_map(|s| s.to_be_bytes()).collect(),
    };
    let mut out = Vec::with_capacity(interleaved.len() / 2 + 64);
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    out.extend_from_slice(&(channels as u16).to_be_bytes());
    out.extend_from_slice(&(h as u32).to_be_bytes());
    out.extend_from_slice(&(w as u32).to_be_bytes());
    out.extend_from_slice(&((bps * 8) as u16).to_be_bytes());
    out.extend_from_slice(&mode.to_be_bytes());
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&1u16.to_be_bytes());
    let mut counts = Vec::with_capacity(channels * h * 2);
    let mut rows = Vec::new();
    let mut row = vec![0u8; w * bps];
    for c in 0..channels {
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * channels + c) * bps;
                row[x * bps..(x + 1) * bps].copy_from_slice(&interleaved[at..at + bps]);
            }
            let before = rows.len();
            packbits_row(&row, &mut rows);
            let len = rows.len() - before;
            counts.extend_from_slice(
                &u16::try_from(len)
                    .map_err(|_| Error::unsupported(CODEC, "row too long"))?
                    .to_be_bytes(),
            );
        }
    }
    out.extend_from_slice(&counts);
    out.extend_from_slice(&rows);
    Ok(out)
}
