//! DNG writer: the picture is stored as an uncompressed 16-bit RGGB Bayer mosaic (one sample per pixel, taken from
//! the matching channel), with the tags DNG readers need. The values are written as linear sensor data with an
//! sRGB colour matrix and neutral white balance, so a reader's development gives back roughly the original image
//! (half of the colour samples are lost to the mosaic, the rest is interpolated).

use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "dng";

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    data: Vec<u8>,
}

fn short(tag: u16, values: &[u16]) -> Entry {
    Entry {
        tag,
        kind: 3,
        count: values.len() as u32,
        data: values.iter().flat_map(|v| v.to_le_bytes()).collect(),
    }
}

fn long(tag: u16, value: u32) -> Entry {
    Entry {
        tag,
        kind: 4,
        count: 1,
        data: value.to_le_bytes().to_vec(),
    }
}

fn bytes(tag: u16, values: &[u8]) -> Entry {
    Entry {
        tag,
        kind: 1,
        count: values.len() as u32,
        data: values.to_vec(),
    }
}

fn ascii(tag: u16, text: &str) -> Entry {
    let mut data = text.as_bytes().to_vec();
    data.push(0);
    Entry {
        tag,
        kind: 2,
        count: data.len() as u32,
        data,
    }
}

fn rationals(tag: u16, signed: bool, pairs: &[(i32, i32)]) -> Entry {
    let data = pairs
        .iter()
        .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()])
        .flatten()
        .collect();
    Entry {
        tag,
        kind: if signed { 10 } else { 5 },
        count: pairs.len() as u32,
        data,
    }
}

/// XYZ (D65) to linear sRGB.
const COLOR_MATRIX: [(i32, i32); 9] = [
    (32406, 10000),
    (-15372, 10000),
    (-4986, 10000),
    (-9689, 10000),
    (18758, 10000),
    (415, 10000),
    (557, 10000),
    (-2040, 10000),
    (10570, 10000),
];

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width(), image.height());
    let strip_len =
        u32::try_from(u64::from(w) * u64::from(h) * 2).map_err(|_| Error::unsupported(CODEC, "image above 4 GiB"))?;
    let rgb = image.to_color(ColorType::Rgb);
    let max = u32::from(rgb.max_value()).max(1);
    let wide: Vec<u16> = rgb
        .samples_u16()
        .iter()
        .map(|&v| (u32::from(v) * 65535 / max).min(65535) as u16)
        .collect();
    let mut mosaic = Vec::with_capacity(strip_len as usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let channel = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            mosaic.extend_from_slice(&wide[(y * w as usize + x) * 3 + channel].to_le_bytes());
        }
    }

    let build = |strip_offset: u32| {
        vec![
            long(254, 0),
            long(256, w),
            long(257, h),
            short(258, &[16]),
            short(259, &[1]),
            short(262, &[32803]),
            ascii(271, "imgalifier"),
            ascii(272, "synthetic"),
            long(273, strip_offset),
            short(277, &[1]),
            long(278, h),
            long(279, strip_len),
            short(284, &[1]),
            short(33421, &[2, 2]),
            bytes(33422, &[0, 1, 1, 2]),
            bytes(50706, &[1, 4, 0, 0]),
            bytes(50707, &[1, 1, 0, 0]),
            ascii(50708, "imgalifier synthetic"),
            short(50714, &[0]),
            long(50717, 65535),
            rationals(50721, true, &COLOR_MATRIX),
            rationals(50728, false, &[(1, 1), (1, 1), (1, 1)]),
            short(50778, &[21]),
        ]
    };
    let count = build(0).len();
    let extra_len: usize = build(0)
        .iter()
        .filter(|e| e.data.len() > 4)
        .map(|e| e.data.len().next_multiple_of(2))
        .sum();
    let ifd_len = 2 + 12 * count + 4;
    let strip_offset =
        u32::try_from(8 + ifd_len + extra_len).map_err(|_| Error::unsupported(CODEC, "image above 4 GiB"))?;
    let entries = build(strip_offset);

    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&(count as u16).to_le_bytes());
    let mut extra = Vec::new();
    for e in &entries {
        out.extend_from_slice(&e.tag.to_le_bytes());
        out.extend_from_slice(&e.kind.to_le_bytes());
        out.extend_from_slice(&e.count.to_le_bytes());
        if e.data.len() <= 4 {
            out.extend_from_slice(&e.data);
            out.extend(std::iter::repeat_n(0, 4 - e.data.len()));
        } else {
            out.extend_from_slice(&((8 + ifd_len + extra.len()) as u32).to_le_bytes());
            extra.extend_from_slice(&e.data);
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extra);
    out.extend_from_slice(&mosaic);
    Ok(out)
}
