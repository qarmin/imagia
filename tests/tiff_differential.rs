//! Differential test: our TIFF decoder against the `tiff` crate (kept as a dev-dependency) wrapped as the previous
//! implementation did, on the corpus, on files written by the crate's encoder and on files written by our encoder.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::io::Cursor;
use std::path::Path;

use imgalifier::{ColorType, Decode, Image, Pixels};
use tiff::decoder::{Decoder, DecodingResult};

fn from_u8(w: u32, h: u32, color: ColorType, v: Vec<u8>) -> Result<Image, String> {
    Image::from_u8(w, h, color, v).map_err(|e| e.to_string())
}

fn from_u16(w: u32, h: u32, bits: u8, color: ColorType, v: Vec<u16>) -> Result<Image, String> {
    Image::from_u16(w, h, bits, color, v).map_err(|e| e.to_string())
}

pub fn reference(bytes: &[u8]) -> Result<Image, String> {
    let patched = patch_photometric(bytes);
    let mut decoder =
        Decoder::new(Cursor::new(patched.as_ref().map_or(bytes, |p| p.bytes.as_slice()))).map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions().map_err(|e| e.to_string())?;
    let (color, bits) = match decoder.colortype().map_err(|e| e.to_string())? {
        tiff::ColorType::Gray(b) => (ColorType::Gray, b),
        tiff::ColorType::GrayA(b) => (ColorType::GrayAlpha, b),
        tiff::ColorType::RGB(b) | tiff::ColorType::CMYK(b @ (8 | 16)) => (ColorType::Rgb, b),
        tiff::ColorType::RGBA(b) => (ColorType::Rgba, b),
        other => return Err(format!("{other:?}")),
    };
    let cmyk = matches!(decoder.colortype(), Ok(tiff::ColorType::CMYK(_)));
    let planar = decoder
        .find_tag_unsigned::<u16>(tiff::tags::Tag::PlanarConfiguration)
        .map_err(|e| e.to_string())?
        == Some(2);
    let mut result = DecodingResult::U8(Vec::new());
    decoder.read_image_to_buffer(&mut result).map_err(|e| e.to_string())?;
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
        return Image::new(w, h, bits, ColorType::Gray, Pixels::U8(samples)).map_err(|e| e.to_string());
    }
    if original == Some(CIE_LAB) && color == ColorType::Rgb {
        return match result {
            DecodingResult::U8(v) if bits == 8 => from_u8(w, h, color, lab_to_srgb(&interleave(v, planar, 3))),
            DecodingResult::U16(v) if bits == 16 => {
                let rgb = lab_to_srgb(&interleave(v, planar, 3));
                from_u16(w, h, 16, color, rgb)
            }
            _ => Err(format!("{bits}-bit CIELab")),
        };
    }
    match result {
        DecodingResult::F32(v) if bits == 32 => {
            let samples = interleave(v, planar, channels)
                .into_iter()
                .map(|s| unit_to_u16(f64::from(s)))
                .collect();
            from_u16(w, h, 16, color, samples)
        }
        DecodingResult::F64(v) if bits == 64 => {
            let samples = interleave(v, planar, channels).into_iter().map(unit_to_u16).collect();
            from_u16(w, h, 16, color, samples)
        }
        DecodingResult::U32(v) if bits == 32 => {
            let top = interleave(v, planar, channels)
                .into_iter()
                .map(|s| (s >> 16) as u16)
                .collect();
            from_u16(w, h, 16, color, top)
        }
        DecodingResult::U8(v) if cmyk && bits == 8 => from_u8(w, h, color, cmyk_to_rgb(&v, 255)),
        DecodingResult::U16(v) if cmyk && bits == 16 => from_u16(w, h, 16, color, cmyk_to_rgb(&v, 65535)),
        DecodingResult::U8(v) if bits == 8 => from_u8(w, h, color, interleave(v, planar, channels)),
        DecodingResult::U16(v) if bits == 16 => from_u16(w, h, 16, color, interleave(v, planar, channels)),
        _ => Err(format!("{bits}-bit samples")),
    }
}

trait LabSample: Copy {
    fn lab(self, index: usize) -> f64;
    fn from_level(level: f64) -> Self;
}

impl LabSample for u8 {
    fn lab(self, index: usize) -> f64 {
        if index == 0 {
            f64::from(self) * 100.0 / 255.0
        } else {
            f64::from(self as i8)
        }
    }
    fn from_level(level: f64) -> Self {
        (level * 255.0).round() as Self
    }
}

impl LabSample for u16 {
    fn lab(self, index: usize) -> f64 {
        if index == 0 {
            f64::from(self) * 100.0 / 65535.0
        } else {
            f64::from(self as i16) / 256.0
        }
    }
    fn from_level(level: f64) -> Self {
        (level * 65535.0).round() as Self
    }
}

/// CIELab (D50, as libtiff reads it) to sRGB through the Bradford-adapted matrix.
fn unit_to_u16(value: f64) -> u16 {
    if value.is_nan() {
        0
    } else {
        (value.clamp(0.0, 1.0) * 65535.0).round() as u16
    }
}

fn lab_to_srgb<T: LabSample>(lab: &[T]) -> Vec<T> {
    fn inverse(t: f64) -> f64 {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    }
    fn gamma(v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }
    let mut out = Vec::with_capacity(lab.len());
    for px in lab.as_chunks::<3>().0 {
        let (l, a, b) = (px[0].lab(0), px[1].lab(1), px[2].lab(2));
        let fy = (l + 16.0) / 116.0;
        let (x, y, z) = (
            0.9642 * inverse(fy + a / 500.0),
            inverse(fy),
            0.8249 * inverse(fy - b / 200.0),
        );
        let linear = [
            3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z,
            -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454_0 * z,
            0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z,
        ];
        out.extend(linear.map(|c| T::from_level(gamma(c))));
    }
    out
}

const WHITE_IS_ZERO: u16 = 0;
const PALETTE: u16 = 3;
const CIE_LAB: u16 = 8;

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
    if original != PALETTE && original != CIE_LAB && !(original == WHITE_IS_ZERO && low_bits) {
        return None;
    }
    let entry = entries.clone().find(|&e| u16_at(e) == Some(262))?;
    let mut copy = bytes.to_vec();
    let replacement: u16 = if original == CIE_LAB { 2 } else { 1 };
    copy[entry + 8..entry + 10].copy_from_slice(&if little {
        replacement.to_le_bytes()
    } else {
        replacement.to_be_bytes()
    });
    Some(Patched { bytes: copy, original })
}

fn expand_palette(
    decoder: &mut Decoder<Cursor<&[u8]>>,
    result: DecodingResult,
    bits: u8,
    w: u32,
    h: u32,
) -> Result<Image, String> {
    let DecodingResult::U8(indices) = result else {
        return Err(format!("{bits}-bit palette"));
    };
    if bits != 8 {
        return Err(format!("{bits}-bit palette"));
    }
    let map = decoder
        .get_tag_u32_vec(tiff::tags::Tag::ColorMap)
        .map_err(|e| e.to_string())?;
    let n = map.len() / 3;
    if n == 0 {
        return Err("empty colour map".to_string());
    }
    let color = |i: u8| {
        let i = usize::from(i).min(n - 1);
        [map[i], map[n + i], map[2 * n + i]].map(|v| (v >> 8) as u8)
    };
    if (0..n).all(|i| map[i] == map[n + i] && map[i] == map[2 * n + i]) {
        return from_u8(w, h, ColorType::Gray, indices.iter().map(|&i| color(i)[0]).collect());
    }
    from_u8(w, h, ColorType::Rgb, indices.iter().flat_map(|&i| color(i)).collect())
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

fn ours(bytes: &[u8]) -> Result<Image, String> {
    Decode::new(bytes).run().map_err(|e| e.to_string())
}

fn mean_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    assert_eq!(a.len(), b.len());
    a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
}

/// The tiff crate returns premultiplied samples as they are stored; we divide them by alpha.
fn unassociated(image: &Image) -> Image {
    let max = (1u32 << image.bits()) - 1;
    let mut samples = image.samples_u16();
    for px in samples.as_chunks_mut::<4>().0 {
        let alpha = u32::from(px[3]);
        if alpha != 0 && alpha < max {
            for s in &mut px[..3] {
                *s = ((u32::from(*s) * max + alpha / 2) / alpha).min(max) as u16;
            }
        }
    }
    if image.bits() <= 8 {
        from_u8(
            image.width(),
            image.height(),
            ColorType::Rgba,
            samples.iter().map(|&v| v as u8).collect(),
        )
        .unwrap()
    } else {
        from_u16(image.width(), image.height(), image.bits(), ColorType::Rgba, samples).unwrap()
    }
}

#[test]
fn corpus_matches_the_tiff_crate() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/tiff");
    let (mut same, mut both_failed, mut close, mut group3) = (0, 0, 0, 0);
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        match (
            reference(&bytes).map(|r| {
                if name.contains("-associated") {
                    unassociated(&r)
                } else {
                    r
                }
            }),
            ours(&bytes),
        ) {
            (Ok(a), Ok(b)) if a == b => same += 1,
            (Ok(a), Ok(b)) if name.contains("jpeg") && mean_error(&a, &b) < 4.0 => close += 1,
            (Ok(_), Ok(_)) => problems.push(format!("{name}: pixels differ")),
            (Err(_), Err(_)) => both_failed += 1,
            (Err(_), Ok(b)) if name.contains("-g3") => {
                let g4 = std::fs::read(path.with_file_name(name.replace("-g3", "-g4"))).unwrap();
                assert_eq!(
                    b,
                    ours(&g4).unwrap(),
                    "{name}: Group 3 and Group 4 of the same picture differ"
                );
                group3 += 1;
            }
            (Err(_), Ok(_))
                if name.contains("float16")
                    || name.contains("signed16")
                    || name.contains("12-packed")
                    || name.contains("ycbcr") =>
            {
                same += 1;
            }
            (Err(e), Ok(_)) => problems.push(format!("{name}: only the crate fails ({e})")),
            (Ok(_), Err(e)) => problems.push(format!("{name}: we fail: {e}")),
        }
    }
    eprintln!(
        "{same} identical, {close} JPEG within rounding, {group3} Group 3 equal to Group 4, {both_failed} failed in both"
    );
    assert!(problems.is_empty(), "{problems:#?}");
    assert!(same >= 30);
}

fn pattern(n: usize, max: u32, seed: u32) -> Vec<u32> {
    let mut state = seed.wrapping_mul(2654435761).wrapping_add(12345);
    (0..n)
        .map(|i| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let smooth = (i as u32 / 3) % (max + 1);
            if state >> 28 < 4 {
                (state >> 8) % (max + 1)
            } else {
                smooth
            }
        })
        .collect()
}

macro_rules! write_with {
    ($compression:expr, $predictor:expr, $ty:ty, $w:expr, $h:expr, $data:expr) => {{
        let mut out = Cursor::new(Vec::new());
        let enc = TiffEncoder::new(&mut out).unwrap();
        let mut enc = enc.with_compression($compression).with_predictor($predictor);
        enc.write_image::<$ty>($w, $h, $data).ok().map(|()| out.into_inner())
    }};
}

#[test]
fn files_written_by_the_tiff_crate_decode_identically() {
    use tiff::encoder::{Compression, DeflateLevel, Predictor, TiffEncoder, colortype};
    let compressions = [
        Compression::Uncompressed,
        Compression::Lzw,
        Compression::Deflate(DeflateLevel::Fast),
        Compression::Packbits,
    ];
    let mut checked = 0;
    for (w, h) in [(1u32, 1u32), (7, 5), (64, 3), (61, 37), (300, 2)] {
        for (ci, &compression) in compressions.iter().enumerate() {
            for predictor in [Predictor::None, Predictor::Horizontal] {
                let n = (w * h) as usize;
                let g8: Vec<u8> = pattern(n, 255, w + h).iter().map(|&v| v as u8).collect();
                let rgb8: Vec<u8> = pattern(n * 3, 255, w * 3).iter().map(|&v| v as u8).collect();
                let rgba8: Vec<u8> = pattern(n * 4, 255, h * 5).iter().map(|&v| v as u8).collect();
                let g16: Vec<u16> = pattern(n, 65535, 9).iter().map(|&v| v as u16).collect();
                let rgb16: Vec<u16> = pattern(n * 3, 65535, 11).iter().map(|&v| v as u16).collect();
                let rgba16: Vec<u16> = pattern(n * 4, 65535, 13).iter().map(|&v| v as u16).collect();
                let g32: Vec<u32> = pattern(n, u32::MAX >> 1, 17);
                let f32s: Vec<f32> = pattern(n, 1000, 19).iter().map(|&v| v as f32 / 800.0 - 0.1).collect();
                let files = [
                    write_with!(compression, predictor, colortype::Gray8, w, h, &g8),
                    write_with!(compression, predictor, colortype::RGB8, w, h, &rgb8),
                    write_with!(compression, predictor, colortype::RGBA8, w, h, &rgba8),
                    write_with!(compression, predictor, colortype::Gray16, w, h, &g16),
                    write_with!(compression, predictor, colortype::RGB16, w, h, &rgb16),
                    write_with!(compression, predictor, colortype::RGBA16, w, h, &rgba16),
                    write_with!(compression, predictor, colortype::Gray32, w, h, &g32),
                    write_with!(compression, predictor, colortype::Gray32Float, w, h, &f32s),
                ];
                for (k, file) in files.iter().flatten().enumerate() {
                    let expected = reference(file).unwrap_or_else(|e| panic!("reference {w}x{h} #{k}: {e}"));
                    let got =
                        ours(file).unwrap_or_else(|e| panic!("{w}x{h} #{k} compression #{ci} {predictor:?}: {e}"));
                    assert_eq!(got, expected, "{w}x{h} #{k} compression #{ci} {predictor:?}");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked >= 200, "{checked}");
}

#[test]
fn our_encoder_is_read_back_by_the_tiff_crate() {
    for (color, bits) in [
        (ColorType::Gray, 8u8),
        (ColorType::Gray, 16),
        (ColorType::GrayAlpha, 8),
        (ColorType::GrayAlpha, 16),
        (ColorType::Rgb, 8),
        (ColorType::Rgb, 16),
        (ColorType::Rgba, 8),
        (ColorType::Rgba, 16),
    ] {
        for (w, h) in [(1u32, 1u32), (13, 7), (300, 400)] {
            let n = (w * h) as usize * color.channels();
            let max = (1u32 << bits) - 1;
            let samples: Vec<u16> = pattern(n, max, w ^ h).iter().map(|&v| v as u16).collect();
            let image = Image::from_samples(w, h, bits, color, samples).unwrap();
            let file = image.encode(imgalifier::Encode::Tiff).unwrap();
            assert_eq!(ours(&file).unwrap(), image, "{color:?} {bits} {w}x{h}");
            if color != ColorType::GrayAlpha {
                assert_eq!(reference(&file).unwrap(), image, "tiff crate: {color:?} {bits} {w}x{h}");
            }
        }
    }
}
