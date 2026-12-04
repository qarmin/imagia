//! TIFF through the `tiff` crate: 8- and 16-bit gray, gray+alpha, RGB, RGBA. Encodes with Deflate.

use std::io::Cursor;

use tiff::decoder::{Decoder, DecodingResult};
use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "tiff";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX);
    let patched = patch_photometric(bytes);
    let mut decoder = Decoder::new(Cursor::new(patched.as_ref().map_or(bytes, |p| p.bytes.as_slice())))
        .map_err(|e| Error::corrupt(CODEC, e))?
        .with_limits(limits);
    let (w, h) = decoder.dimensions().map_err(|e| Error::corrupt(CODEC, e))?;
    let (color, bits) = match decoder.colortype().map_err(|e| Error::corrupt(CODEC, e))? {
        tiff::ColorType::Gray(b) => (ColorType::Gray, b),
        tiff::ColorType::GrayA(b) => (ColorType::GrayAlpha, b),
        tiff::ColorType::RGB(b) | tiff::ColorType::CMYK(b @ (8 | 16)) => (ColorType::Rgb, b),
        tiff::ColorType::RGBA(b) => (ColorType::Rgba, b),
        other => return Err(Error::unsupported(CODEC, format!("{other:?}"))),
    };
    let cmyk = matches!(decoder.colortype(), Ok(tiff::ColorType::CMYK(_)));
    options.limits.check(w, h, if cmyk { 4 } else { color.channels() }, 2)?;
    let planar = decoder
        .find_tag_unsigned::<u16>(tiff::tags::Tag::PlanarConfiguration)
        .map_err(|e| Error::corrupt(CODEC, e))?
        == Some(2);
    let mut result = DecodingResult::U8(Vec::new());
    decoder
        .read_image_to_buffer(&mut result)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let channels = if cmyk { 4 } else { color.channels() };
    let original = patched.as_ref().map(|p| p.original);
    if original == Some(PALETTE) {
        return expand_palette(&mut decoder, result, bits, w, h);
    }
    if let (DecodingResult::U8(v), 1 | 2 | 4, ColorType::Gray) = (&result, bits, color) {
        let mut samples = unpack_bits(v, bits, w as usize);
        if original == Some(WHITE_IS_ZERO) {
            let max = (1u8 << bits) - 1;
            for v in &mut samples {
                *v = max - *v;
            }
        }
        return Image::new(w, h, bits, ColorType::Gray, Pixels::U8(samples));
    }
    match result {
        DecodingResult::U8(v) if cmyk && bits == 8 => Image::from_u8(w, h, color, cmyk_to_rgb(&v, 255)),
        DecodingResult::U16(v) if cmyk && bits == 16 => Image::from_u16(w, h, 16, color, cmyk_to_rgb(&v, 65535)),
        DecodingResult::U8(v) if bits == 8 => Image::from_u8(w, h, color, interleave(v, planar, channels)),
        DecodingResult::U16(v) if bits == 16 => Image::from_u16(w, h, 16, color, interleave(v, planar, channels)),
        _ => Err(Error::unsupported(CODEC, format!("{bits}-bit samples"))),
    }
}

const WHITE_IS_ZERO: u16 = 0;
const PALETTE: u16 = 3;

struct Patched {
    bytes: Vec<u8>,
    original: u16,
}

/// The `tiff` crate refuses palette images and inverts WhiteIsZero below 8 bits only for some row alignments. A copy of
/// the file whose first IFD says "black is zero" decodes those as plain gray indices or samples; the caller applies the
/// colour map or the inversion afterwards, as told by `original`.
fn patch_photometric(bytes: &[u8]) -> Option<Patched> {
    let little = match bytes.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b = bytes.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let ifd = {
        let b = bytes.get(4..8)?;
        (if little {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }) as usize
    };
    let entries = (0..usize::from(u16_at(ifd)?)).map(|k| ifd + 2 + 12 * k);
    let inline_short = |tag: u16| {
        entries
            .clone()
            .find(|&e| u16_at(e) == Some(tag) && u16_at(e + 2) == Some(3))
            .and_then(|e| u16_at(e + 8))
    };
    let original = inline_short(262)?;
    let low_bits = matches!(inline_short(258), Some(1 | 2 | 4));
    if original != PALETTE && !(original == WHITE_IS_ZERO && low_bits) {
        return None;
    }
    let entry = entries.clone().find(|&e| u16_at(e) == Some(262))?;
    let mut copy = bytes.to_vec();
    copy[entry + 8..entry + 10].copy_from_slice(&if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() });
    Some(Patched { bytes: copy, original })
}

fn expand_palette(
    decoder: &mut Decoder<Cursor<&[u8]>>,
    result: DecodingResult,
    bits: u8,
    w: u32,
    h: u32,
) -> Result<Image> {
    let DecodingResult::U8(indices) = result else {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit palette")));
    };
    if bits != 8 {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit palette")));
    }
    let map = decoder
        .get_tag_u32_vec(tiff::tags::Tag::ColorMap)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let n = map.len() / 3;
    if n == 0 {
        return Err(Error::corrupt(CODEC, "empty colour map"));
    }
    let color = |i: u8| {
        let i = usize::from(i).min(n - 1);
        [map[i], map[n + i], map[2 * n + i]].map(|v| (v >> 8) as u8)
    };
    if (0..n).all(|i| map[i] == map[n + i] && map[i] == map[2 * n + i]) {
        return Image::from_u8(w, h, ColorType::Gray, indices.iter().map(|&i| color(i)[0]).collect());
    }
    Image::from_u8(w, h, ColorType::Rgb, indices.iter().flat_map(|&i| color(i)).collect())
}

/// Rows of packed 1, 2 or 4-bit samples, each row starting on a byte, most significant bits first.
fn unpack_bits(packed: &[u8], bits: u8, width: usize) -> Vec<u8> {
    let per_byte = 8 / usize::from(bits);
    let stride = width.div_ceil(per_byte);
    let mask = (1u8 << bits) - 1;
    packed
        .chunks_exact(stride)
        .flat_map(|row| {
            (0..width).map(move |x| (row[x / per_byte] >> (8 - usize::from(bits) * (x % per_byte + 1))) & mask)
        })
        .collect()
}

fn cmyk_to_rgb<T: Copy + Into<u32> + TryFrom<u32>>(cmyk: &[T], max: u32) -> Vec<T> {
    let mut out = Vec::with_capacity(cmyk.len() / 4 * 3);
    for px in cmyk.as_chunks::<4>().0 {
        let k = max - px[3].into();
        for &ink in &px[..3] {
            let v = (max - ink.into()) * k / max;
            out.push(T::try_from(v).unwrap_or(px[0]));
        }
    }
    out
}

fn interleave<T: Copy + Default>(planes: Vec<T>, planar: bool, channels: usize) -> Vec<T> {
    if !planar || channels == 1 || !planes.len().is_multiple_of(channels) {
        return planes;
    }
    let plane_len = planes.len() / channels;
    let mut out = vec![T::default(); planes.len()];
    for (c, plane) in planes.chunks_exact(plane_len).enumerate() {
        for (dst, &v) in out[c..].iter_mut().step_by(channels).zip(plane) {
            *dst = v;
        }
    }
    out
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let encoder = TiffEncoder::new(&mut out).map_err(|e| Error::unsupported(CODEC, e))?;
    let mut encoder = encoder.with_compression(Compression::Deflate(DeflateLevel::Balanced));
    let (w, h) = (image.width(), image.height());
    let result = match (image.color(), image.pixels()) {
        (ColorType::Gray, Pixels::U8(v)) => encoder.write_image::<colortype::Gray8>(w, h, v),
        (ColorType::Gray, Pixels::U16(v)) => encoder.write_image::<colortype::Gray16>(w, h, v),
        (ColorType::Rgb, Pixels::U8(v)) => encoder.write_image::<colortype::RGB8>(w, h, v),
        (ColorType::Rgb, Pixels::U16(v)) => encoder.write_image::<colortype::RGB16>(w, h, v),
        (ColorType::Rgba, Pixels::U8(v)) => encoder.write_image::<colortype::RGBA8>(w, h, v),
        (ColorType::Rgba, Pixels::U16(v)) => encoder.write_image::<colortype::RGBA16>(w, h, v),
        (ColorType::GrayAlpha, _) => return Err(Error::unsupported(CODEC, "gray with alpha")),
    };
    result.map_err(|e| Error::unsupported(CODEC, e))?;
    Ok(out.into_inner())
}
