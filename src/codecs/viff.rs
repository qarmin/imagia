//! Khoros VIFF (`.xv`): a 1024-byte header, an optional colour map, then band-sequential samples. Byte storage only
//! (what ImageMagick and Khoros write for images), both byte orders; band counts 1 to 4, one-band images may carry a map.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "viff";
const HEADER: usize = 1024;

pub(crate) fn is_viff(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER && bytes[0] == 0xAB && bytes[1] == 1
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_viff(bytes) {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let big = match bytes[4] {
        2 => true,
        8 => false,
        other => return Err(Error::unsupported(CODEC, format!("machine dependency {other}"))),
    };
    let word = |at: usize| {
        let b = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        (if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        }) as usize
    };
    let (w, h, bands) = (word(520), word(524), word(560));
    let (storage, encode, map_scheme, map_storage, map_rows, map_cols) =
        (word(564), word(568), word(572), word(576), word(580), word(584));
    if w == 0 || h == 0 || !(1..=4).contains(&bands) {
        return Err(Error::corrupt(CODEC, format!("size {w}x{h} with {bands} bands")));
    }
    if storage != 1 || encode != 0 || word(556) != 1 {
        return Err(Error::unsupported(
            CODEC,
            format!("storage {storage}, encoding {encode}, {} images", word(556)),
        ));
    }
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let mut at = HEADER;
    let mut map = None;
    if map_scheme != 0 {
        if map_scheme != 1 || map_storage != 1 || bands != 1 || !(1..=3).contains(&map_rows) || map_cols == 0 {
            return Err(Error::unsupported(CODEC, "colour map layout"));
        }
        let size = map_rows * map_cols;
        map = Some(
            bytes
                .get(at..at + size)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated map"))?,
        );
        at += size;
    }
    let plane = w * h;
    let data = bytes
        .get(at..at + plane * bands)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
    if let Some(map) = map {
        let colour = |index: u8, row: usize| {
            let row = row.min(map_rows - 1);
            map[row * map_cols + usize::from(index).min(map_cols - 1)]
        };
        let mut out = Vec::with_capacity(plane * 3);
        for &index in data {
            out.extend_from_slice(&[colour(index, 0), colour(index, 1), colour(index, 2)]);
        }
        return Image::from_u8(w as u32, h as u32, ColorType::Rgb, out);
    }
    let color = match bands {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let mut out = vec![0u8; plane * bands];
    for band in 0..bands {
        for (i, &v) in data[band * plane..(band + 1) * plane].iter().enumerate() {
            out[i * bands + band] = v;
        }
    }
    Image::from_u8(w as u32, h as u32, color, out)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let image = if image.color() == ColorType::GrayAlpha {
        image.to_color(ColorType::Rgba)
    } else {
        image.clone()
    };
    let bands = image.color().channels();
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut out = vec![0u8; HEADER];
    out[..5].copy_from_slice(&[0xAB, 1, 1, 3, 2]);
    let mut put = |at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_be_bytes());
    put(520, w as u32);
    put(524, h as u32);
    put(532, u32::MAX);
    put(536, u32::MAX);
    put(540, 0x3F80_0000);
    put(544, 0x3F80_0000);
    put(548, 1);
    put(556, 1);
    put(560, bands as u32);
    put(564, 1);
    let samples = image.as_u8().unwrap_or_default();
    for band in 0..bands {
        out.extend((0..w * h).map(|i| samples[i * bands + band]));
    }
    Ok(out)
}
