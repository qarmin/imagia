//! MATLAB level 5 MAT files holding one 2-D or 3-D numeric array of 8 or 16-bit unsigned samples (what `ImageMagick`
//! writes): 2-D is gray, a third dimension of 2, 3 or 4 is gray-alpha, RGB or RGBA. Column-major, both byte orders,
//! zlib-compressed elements. Other classes (complex, sparse, floating point, structs) are refused.

use imagia::{ColorType, Error, Image, Pixels, Result};

use crate::{Options, support::unsupported};

const CODEC: &str = "mat";
const MAGIC: &[u8] = b"MATLAB 5.0 MAT-file";
const MI_UINT8: u32 = 2;
const MI_UINT16: u32 = 4;
const MI_UINT32: u32 = 6;
const MI_INT32: u32 = 5;
const MI_MATRIX: u32 = 14;
const MI_COMPRESSED: u32 = 15;

const MAX_ARRAY_HEADER: usize = 1 << 16;
const MAX_ELEMENT: usize = 1 << 30;

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
}

pub(crate) fn is_mat(bytes: &[u8]) -> bool {
    bytes.len() >= 128 && bytes.starts_with(MAGIC)
}

struct Reader {
    big: bool,
}

impl Reader {
    fn u32(&self, b: &[u8], at: usize) -> Result<u32> {
        let v = b.get(at..at + 4).ok_or_else(|| corrupt("truncated element"))?;
        let v = [v[0], v[1], v[2], v[3]];
        Ok(if self.big {
            u32::from_be_bytes(v)
        } else {
            u32::from_le_bytes(v)
        })
    }

    /// Type, payload and the offset of the next element.
    fn element<'a>(&self, b: &'a [u8], at: usize) -> Result<(u32, &'a [u8], usize)> {
        let first = self.u32(b, at)?;
        let (kind, size, start) = if first >> 16 != 0 {
            (first & 0xFFFF, (first >> 16) as usize, at + 4)
        } else {
            (first, self.u32(b, at + 4)? as usize, at + 8)
        };
        let payload = b
            .get(start..start.checked_add(size).ok_or_else(|| corrupt("bad size"))?)
            .ok_or_else(|| corrupt("truncated element"))?;
        let next = if first >> 16 != 0 {
            at + 8
        } else if kind == MI_COMPRESSED {
            start + size
        } else {
            start + size.div_ceil(8) * 8
        };
        Ok((kind, payload, next))
    }
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if !is_mat(bytes) {
        return Err(corrupt("missing header"));
    }
    let reader = Reader {
        big: &bytes[126..128] == b"MI",
    };
    let mut at = 128;
    while at < bytes.len() {
        let (kind, payload, next) = reader.element(bytes, at)?;
        at = next;
        let owned;
        let (kind, payload) = if kind == MI_COMPRESSED {
            // the element holds the array and a header of names and dimensions
            let limit = usize::try_from(options.limits.max_bytes)
                .unwrap_or(usize::MAX)
                .saturating_add(MAX_ARRAY_HEADER)
                .min(MAX_ELEMENT);
            owned = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(payload, limit)
                .map_err(|_| corrupt("bad zlib data"))?;
            let (kind, inner, _) = reader.element(&owned, 0)?;
            (kind, inner)
        } else {
            (kind, payload)
        };
        if kind == MI_MATRIX {
            return decode_matrix(&reader, payload, options);
        }
    }
    Err(corrupt("no matrix"))
}

fn decode_matrix(reader: &Reader, body: &[u8], options: &Options) -> Result<Image> {
    let (kind, flags, at) = reader.element(body, 0)?;
    if kind != MI_UINT32 || flags.len() < 8 {
        return Err(corrupt("missing array flags"));
    }
    let flag_word = reader.u32(flags, 0)?;
    if flag_word & 0x0800 != 0 || !(6..=15).contains(&(flag_word & 0xFF)) {
        return Err(unsupported(CODEC, "complex, sparse or non-numeric arrays"));
    }
    let (kind, dims, at) = reader.element(body, at)?;
    if kind != MI_INT32 || !(2..=3).contains(&(dims.len() / 4)) || dims.len() % 4 != 0 {
        return Err(unsupported(CODEC, "dimensions"));
    }
    let dim = |i: usize| {
        if i * 4 < dims.len() {
            reader.u32(dims, i * 4).map(|v| v as usize)
        } else {
            Ok(1)
        }
    };
    let (h, w, planes) = (dim(0)?, dim(1)?, dim(2)?);
    let (_, _, at) = reader.element(body, at)?;
    let (kind, data, _) = reader.element(body, at)?;
    let color = match planes {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        _ => return Err(unsupported(CODEC, format!("{planes} planes"))),
    };
    if w == 0 || h == 0 {
        return Err(corrupt("empty array"));
    }
    options.limits.check(w as u32, h as u32, planes, 2)?;
    let count = w * h * planes;
    let sample_size = match kind {
        MI_UINT8 => 1,
        MI_UINT16 => 2,
        other => return Err(unsupported(CODEC, format!("data type {other}"))),
    };
    if data.len() < count * sample_size {
        return Err(corrupt("truncated data"));
    }
    let value = |i: usize| -> u16 {
        if sample_size == 1 {
            u16::from(data[i])
        } else {
            let b = [data[i * 2], data[i * 2 + 1]];
            if reader.big {
                u16::from_be_bytes(b)
            } else {
                u16::from_le_bytes(b)
            }
        }
    };
    let mut out = Vec::with_capacity(count);
    for y in 0..h {
        for x in 0..w {
            for p in 0..planes {
                out.push(value((p * w + x) * h + y));
            }
        }
    }
    if sample_size == 1 {
        Image::from_u8(w as u32, h as u32, color, out.iter().map(|&v| v as u8).collect())
    } else {
        Image::new(w as u32, h as u32, 16, color, Pixels::U16(out))
    }
}

fn put_element(out: &mut Vec<u8>, kind: u32, payload: &[u8]) {
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out.resize(out.len().div_ceil(8) * 8, 0);
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h, planes) = (image.width() as usize, image.height() as usize, image.channels());
    // class double with integer storage is what ImageMagick and MATLAB's own image writers produce
    let (class, kind, data): (u32, u32, Vec<u8>) = match image.pixels() {
        Pixels::U8(_) if image.bits() == 8 => (6, MI_UINT8, Vec::with_capacity(w * h * planes)),
        Pixels::U16(_) if image.bits() == 16 => (6, MI_UINT16, Vec::with_capacity(w * h * planes * 2)),
        _ => return Err(unsupported(CODEC, "only 8 and 16-bit samples")),
    };
    let mut data = data;
    for p in 0..planes {
        for x in 0..w {
            for y in 0..h {
                let at = (y * w + x) * planes + p;
                match image.pixels() {
                    Pixels::U8(v) => data.push(v[at]),
                    Pixels::U16(v) => data.extend_from_slice(&v[at].to_le_bytes()),
                }
            }
        }
    }
    let mut body = Vec::new();
    put_element(&mut body, MI_UINT32, &[class.to_le_bytes(), [0; 4]].concat());
    let mut dims = Vec::new();
    for d in [h, w].into_iter().chain((planes > 1).then_some(planes)) {
        dims.extend_from_slice(&(d as u32).to_le_bytes());
    }
    put_element(&mut body, MI_INT32, &dims);
    body.extend_from_slice(&[1, 0, 1, 0, b'M', 0, 0, 0]);
    put_element(&mut body, kind, &data);
    let mut out = vec![b' '; 124];
    let text = b"MATLAB 5.0 MAT-file, written by imagia";
    out[..text.len()].copy_from_slice(text);
    out.extend_from_slice(&[0, 1, b'I', b'M']);
    put_element(&mut out, MI_MATRIX, &body);
    Ok(out)
}
