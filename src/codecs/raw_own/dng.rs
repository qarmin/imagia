//! DNG 1.7.1.0 reader: finds the raw image directory, decodes its strips or tiles into a [`RawMosaic`] and collects the
//! levels, geometry and colour tags. Written from Adobe's published specification only.

use super::{
    Calibration, Cfa, RawMosaic, corrupt,
    opcodes::{self, Opcode},
    samples::{self, Format},
    tiff::{Ifd, Tiff, first_uint, floats, text, uints},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const DNG_VERSION: u16 = 50706;
const PHOTOMETRIC_CFA: u64 = 32803;
const PHOTOMETRIC_LINEAR_RAW: u64 = 34892;
/// Largest strip or tile, in samples; bounds the memory of one decoding job.
const MAX_CHUNK_SAMPLES: usize = 1 << 28;

/// Number of pixels of a directory that holds a raw image, `None` for previews and other pictures.
fn raw_area(tiff: &Tiff<'_>, ifd: &Ifd) -> Option<u64> {
    let photometric = first_uint(tiff, ifd, 262)?;
    if !matches!(photometric, PHOTOMETRIC_CFA | PHOTOMETRIC_LINEAR_RAW) {
        return None;
    }
    Some(first_uint(tiff, ifd, 256)? * first_uint(tiff, ifd, 257)?)
}

struct Chunk {
    offset: usize,
    len: usize,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    plane: usize,
}

fn chunks(
    tiff: &Tiff<'_>,
    ifd: &Ifd,
    width: usize,
    height: usize,
    spp: usize,
    planes: usize,
    bits: u8,
    compressed: bool,
    partial: bool,
) -> Result<Vec<Chunk>> {
    let offsets_tag;
    let counts_tag;
    let tiled;
    let (cw, ch) = if let (Some(tw), Some(th)) = (first_uint(tiff, ifd, 322), first_uint(tiff, ifd, 323)) {
        offsets_tag = 324;
        counts_tag = 325;
        tiled = true;
        (usize::try_from(tw).unwrap_or(0), usize::try_from(th).unwrap_or(0))
    } else {
        offsets_tag = 273;
        counts_tag = 279;
        tiled = false;
        let rows = first_uint(tiff, ifd, 278).map_or(height, |r| usize::try_from(r).unwrap_or(height));
        (width, rows.clamp(1, height))
    };
    if cw == 0 || ch == 0 || cw.saturating_mul(ch).saturating_mul(spp) > MAX_CHUNK_SAMPLES {
        return Err(corrupt("strip or tile size"));
    }
    let offsets = uints(tiff, ifd, offsets_tag);
    let counts = uints(tiff, ifd, counts_tag);
    let across = width.div_ceil(cw);
    let down = height.div_ceil(ch);
    let per_plane = across * down;
    let expected = per_plane * planes;
    if offsets.len() != expected {
        return Err(unsupported(format!(
            "{} chunk offsets for {expected} chunks (damaged)",
            offsets.len()
        )));
    }
    let stride = (cw * spp * usize::from(bits)).div_ceil(8);
    let mut list = Vec::with_capacity(expected);
    for (i, &offset) in offsets.iter().enumerate() {
        let (plane, i) = (i / per_plane, i % per_plane);
        let (x, y) = ((i % across) * cw, (i / across) * ch);
        let given = counts.get(i).copied().and_then(|c| usize::try_from(c).ok());
        let len = match (compressed, given) {
            (_, Some(len)) => len,
            (false, None) => stride * if tiled { ch } else { ch.min(height - y) },
            (true, None) => return Err(corrupt("missing byte counts of compressed data")),
        };
        let offset = usize::try_from(offset).map_err(|_| corrupt("chunk offset"))?;
        // Hasselblad 3FR state the uncompressed size as the byte count of their one JPEG strip.
        let len = match offset.checked_add(len) {
            Some(end) if end <= tiff.data.len() => len,
            _ if partial || (compressed && expected == 1) => tiff.data.len().saturating_sub(offset),
            _ => return Err(corrupt("chunk outside the file").with_kind(crate::ErrorKind::Truncated)),
        };
        list.push(Chunk {
            offset,
            len,
            x,
            y,
            width: cw,
            height: if tiled { ch } else { ch.min(height - y) },
            plane,
        });
    }
    Ok(list)
}

fn build_cfa(tiff: &Tiff<'_>, ifd: &Ifd) -> Result<Option<Cfa>> {
    let Some(pattern) = ifd.get(33422).map(|e| tiff.bytes(e).to_vec()) else {
        return Ok(None);
    };
    let dims = uints(tiff, ifd, 33421);
    let (rows, cols) = match dims.as_slice() {
        [r, c] => (usize::try_from(*r).unwrap_or(0), usize::try_from(*c).unwrap_or(0)),
        _ => return Err(corrupt("CFARepeatPatternDim")),
    };
    if rows == 0 || cols == 0 || rows * cols != pattern.len() || rows > 16 || cols > 16 {
        return Err(corrupt("CFAPattern size"));
    }
    if let Some(layout) = first_uint(tiff, ifd, 50711)
        && layout != 1
    {
        return Err(unsupported(format!("CFALayout {layout} (staggered sensor)")));
    }
    let plane_colours = ifd.get(50710).map_or(&[][..], |e| tiff.bytes(e));
    let pattern = if plane_colours.is_empty() {
        pattern
    } else {
        pattern
            .iter()
            .map(|&p| {
                plane_colours
                    .get(usize::from(p))
                    .copied()
                    .ok_or_else(|| corrupt("CFAPlaneColor"))
            })
            .collect::<Result<Vec<u8>>>()?
    };
    Ok(Some(Cfa { rows, cols, pattern }))
}

/// How samples of more than 16 bits and floating point ones are brought into 16 bits.
#[derive(Clone, Copy)]
pub(super) struct Wide {
    pub float: bool,
    pub scale: f64,
}

impl Default for Wide {
    fn default() -> Self {
        Self {
            float: false,
            scale: 1.0,
        }
    }
}

/// The strips or tiles of a raw directory decoded into one `w * h * spp` sample buffer.
pub(super) fn read_image(
    tiff: &Tiff<'_>,
    raw: &Ifd,
    w: usize,
    h: usize,
    spp: usize,
    bits: u8,
    wide: Wide,
    options: &DecodeOptions,
) -> Result<Vec<u16>> {
    let compression = u16::try_from(first_uint(tiff, raw, 259).unwrap_or(1)).unwrap_or(0);
    let planar = spp > 1 && first_uint(tiff, raw, 284) == Some(2);
    let (chunk_spp, planes) = if planar { (1, spp) } else { (spp, 1) };
    let format = Format {
        compression,
        bits,
        spp: chunk_spp,
        predictor: u16::try_from(first_uint(tiff, raw, 317).unwrap_or(1)).unwrap_or(0),
        little: tiff.little,
        float: wide.float,
        scale: wide.scale,
    };
    let list = chunks(
        tiff,
        raw,
        w,
        h,
        chunk_spp,
        planes,
        bits,
        compression != 1,
        options.partial,
    )?;
    let decoded = crate::threading::map_parallel(&list, options.threads, |c| {
        let data = tiff
            .data
            .get(c.offset..c.offset + c.len)
            .ok_or_else(|| corrupt("chunk outside the file").with_kind(crate::ErrorKind::Truncated))?;
        samples::decode_chunk(data, c.width, c.height, &format, options)
    });
    let mut pixels = vec![0_u16; w * h * spp];
    for (chunk, result) in list.iter().zip(decoded) {
        let data = match result {
            Ok(data) => data,
            Err(_) if options.partial => continue,
            Err(e) => return Err(e),
        };
        let copy_width = chunk.width.min(w - chunk.x);
        for row in 0..chunk.height.min(h - chunk.y) {
            let from = row * chunk.width * chunk_spp;
            let to = ((chunk.y + row) * w + chunk.x) * spp;
            if planar {
                for x in 0..copy_width {
                    pixels[to + x * spp + chunk.plane] = data[from + x];
                }
            } else {
                let n = copy_width * spp;
                pixels[to..to + n].copy_from_slice(&data[from..from + n]);
            }
        }
    }
    Ok(pixels)
}

/// A single-plane CFA image stored as in DNG (strips or tiles, uncompressed or lossless JPEG).
pub(super) fn read_cfa_image(
    tiff: &Tiff<'_>,
    raw: &Ifd,
    w: usize,
    h: usize,
    bits: u8,
    options: &DecodeOptions,
) -> Result<Vec<u16>> {
    read_image(tiff, raw, w, h, 1, bits, Wide::default(), options)
}

/// Parses a DNG into its mosaic. `main` is the directory chain walker of the whole file.
/// The colour description of a DNG or of a DNG-like TIFF (Hasselblad 3FR and FFF): calibrations, analog balance, the
/// as-shot neutral and its chromaticity, each looked up in the raw directory first and then in the root.
pub(super) struct ColourTags {
    pub calibrations: Vec<Calibration>,
    pub analog_balance: Vec<f64>,
    pub as_shot_neutral: Vec<f64>,
    pub as_shot_white_xy: Option<[f64; 2]>,
}

pub(super) fn colour_tags(tiff: &Tiff<'_>, raw: &Ifd, root: &Ifd, colour_planes: usize) -> ColourTags {
    let lookup_floats = |tag| {
        let own = floats(tiff, raw, tag);
        if own.is_empty() { floats(tiff, root, tag) } else { own }
    };
    let lookup_uints = |tag| {
        let own = uints(tiff, raw, tag);
        if own.is_empty() { uints(tiff, root, tag) } else { own }
    };
    let mut calibrations = Vec::new();
    for (colour, forward, calibration, illuminant) in [(50721, 50964, 50723, 50778), (50722, 50965, 50724, 50779)] {
        let matrix = lookup_floats(colour);
        if matrix.len() != colour_planes * 3 {
            continue;
        }
        let optional = |tag, len| Some(lookup_floats(tag)).filter(|m: &Vec<f64>| m.len() == len);
        calibrations.push(Calibration {
            illuminant: lookup_uints(illuminant).first().copied().unwrap_or(0) as u16,
            color_matrix: matrix,
            forward_matrix: optional(forward, 3 * colour_planes),
            camera_calibration: optional(calibration, colour_planes * colour_planes),
        });
    }
    let analog = lookup_floats(50727);
    let neutral = lookup_floats(50728);
    ColourTags {
        calibrations,
        analog_balance: if analog.len() == colour_planes {
            analog
        } else {
            Vec::new()
        },
        as_shot_neutral: if neutral.len() == colour_planes {
            neutral
        } else {
            Vec::new()
        },
        as_shot_white_xy: match lookup_floats(50729).as_slice() {
            [x, y] => Some([*x, *y]),
            _ => None,
        },
    }
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifds = tiff.all_ifds()?;
    let root = ifds
        .iter()
        .find(|i| i.get(DNG_VERSION).is_some())
        .ok_or_else(|| corrupt("no DNGVersion tag"))?;
    let raw = ifds
        .iter()
        .filter_map(|i| raw_area(tiff, i).map(|area| (area, first_uint(tiff, i, 262) == Some(PHOTOMETRIC_CFA), i)))
        .max_by_key(|&(area, cfa, _)| (area, cfa))
        .map(|(_, _, i)| i)
        .ok_or_else(|| corrupt("no raw image directory"))?;
    let lookup_floats = |tag| {
        let own = floats(tiff, raw, tag);
        if own.is_empty() { floats(tiff, root, tag) } else { own }
    };
    let lookup_uints = |tag| {
        let own = uints(tiff, raw, tag);
        if own.is_empty() { uints(tiff, root, tag) } else { own }
    };
    let dimension = |tag| {
        first_uint(tiff, raw, tag)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0)
    };
    let (width, height) = (dimension(256), dimension(257));
    let (Some(width), Some(height)) = (width, height) else {
        return Err(corrupt("image size"));
    };
    let spp = usize::try_from(first_uint(tiff, raw, 277).unwrap_or(1)).unwrap_or(0);
    let bits_list = uints(tiff, raw, 258);
    let bits = match bits_list.first() {
        Some(&b) if bits_list.iter().all(|&v| v == b) && (8..=32).contains(&b) => b as u8,
        _ => return Err(corrupt("BitsPerSample")),
    };
    if spp == 0 || spp > 4 {
        return Err(unsupported("more than four samples per pixel"));
    }
    let float = match first_uint(tiff, raw, 339) {
        None | Some(1) => false,
        Some(3) => true,
        Some(f) => return Err(unsupported(format!("SampleFormat {f}"))),
    };
    let wide_samples = float || bits > 16;
    if wide_samples && !matches!(bits, 16 | 24 | 32) {
        return Err(unsupported(format!("{bits} bits per sample of this kind")));
    }
    let mut white = lookup_floats(50717);
    if white.is_empty() {
        white = vec![
            if float {
                1.0
            } else {
                f64::from((1_u32 << bits.min(31)) - 1)
            };
            spp
        ];
    } else if white.len() < spp {
        white = vec![white[0]; spp];
    }
    let scale = match white.iter().copied().fold(0.0, f64::max) {
        top if wide_samples && top > 0.0 => 65535.0 / top,
        _ => 1.0,
    };
    options.limits.check(width, height, spp, 2)?;
    let (w, h) = (width as usize, height as usize);
    let mut pixels = read_image(tiff, raw, w, h, spp, bits, Wide { float, scale }, options)?;
    let bits = if wide_samples { 16 } else { bits };

    let cfa = if first_uint(tiff, raw, 262) == Some(PHOTOMETRIC_CFA) {
        build_cfa(tiff, raw)?
    } else {
        None
    };
    if spp == 1 && first_uint(tiff, raw, 262) == Some(PHOTOMETRIC_CFA) && cfa.is_none() {
        return Err(corrupt("CFA image without a pattern"));
    }

    let area = {
        let a = lookup_uints(50829);
        match a.as_slice() {
            [t, l, b, r] if t < b && l < r && *b <= u64::from(height) && *r <= u64::from(width) => {
                [*t as u32, *l as u32, *b as u32, *r as u32]
            }
            _ => [0, 0, height, width],
        }
    };
    let (area_w, area_h) = (area[3] - area[1], area[2] - area[0]);
    let table: Vec<u16> = if wide_samples {
        Vec::new()
    } else {
        uints(tiff, raw, 50712).iter().map(|&v| v as u16).collect()
    };
    let mut opcode_list1 = raw
        .get(51008)
        .map(|e| opcodes::parse(tiff.bytes(e)))
        .unwrap_or_default();
    if let Some(&last) = table.last() {
        for op in &mut opcode_list1 {
            if let Opcode::FixBadPixelsConstant { constant } = op {
                *constant = table.get(*constant as usize).map_or(u32::from(last), |&v| u32::from(v));
            }
        }
    }
    if !table.is_empty() {
        let last = table.len() - 1;
        for v in &mut pixels {
            *v = table[usize::from(*v).min(last)];
        }
    }
    let crop = {
        let origin = lookup_floats(50719);
        let size = lookup_floats(50720);
        match (origin.as_slice(), size.as_slice()) {
            ([ox, oy], [sw, sh])
                if *ox >= 0.0
                    && *oy >= 0.0
                    && *sw >= 1.0
                    && *sh >= 1.0
                    && ox + sw <= f64::from(area_w)
                    && oy + sh <= f64::from(area_h) =>
            {
                [*ox as u32, *oy as u32, *sw as u32, *sh as u32]
            }
            _ => [0, 0, area_w, area_h],
        }
    };

    let repeat = lookup_uints(50713);
    let black_repeat = match repeat.as_slice() {
        [r, c] if *r > 0 && *c > 0 && r * c <= 256 => [*r as usize, *c as usize],
        _ => [1, 1],
    };
    let mut black = lookup_floats(50714);
    let wanted = black_repeat[0] * black_repeat[1] * spp;
    if black.len() != wanted {
        black = match black.as_slice() {
            [] => vec![0.0; wanted],
            [only] => vec![*only; wanted],
            other if other.len() == spp => (0..wanted).map(|i| other[i % spp]).collect(),
            _ => return Err(corrupt("BlackLevel count")),
        };
    }
    if wide_samples {
        for v in black.iter_mut().chain(&mut white) {
            *v *= scale;
        }
    }

    let colour_planes = if spp == 1 { cfa.as_ref().map_or(1, |_| 3) } else { spp };
    let colour = colour_tags(tiff, raw, root, colour_planes);
    let make = text(tiff, root, 271);
    let model = {
        let unique = text(tiff, root, 50708);
        if unique.is_empty() {
            text(tiff, root, 272)
        } else {
            unique
        }
    };
    let orientation = first_uint(tiff, root, 274)
        .and_then(|o| u16::try_from(o).ok())
        .unwrap_or(1);
    Ok(RawMosaic {
        make,
        model,
        width,
        height,
        planes: spp,
        bits,
        samples: pixels,
        cfa,
        active_area: area,
        crop,
        black_repeat,
        black,
        black_delta_h: floats(tiff, raw, 50715).iter().map(|v| v * scale).collect(),
        black_delta_v: floats(tiff, raw, 50716).iter().map(|v| v * scale).collect(),
        white,
        calibrations: colour.calibrations,
        analog_balance: colour.analog_balance,
        as_shot_neutral: colour.as_shot_neutral,
        as_shot_white_xy: colour.as_shot_white_xy,
        preview_matrix: None,
        previews: super::mosaic::Previews::default(),
        layout: super::mosaic::SensorLayout::Rectangular,
        opcode_list1,
        opcode_list2: raw
            .get(51009)
            .map(|e| opcodes::parse(tiff.bytes(e)))
            .unwrap_or_default(),
        opcode_list3: raw
            .get(51022)
            .map(|e| opcodes::parse(tiff.bytes(e)))
            .unwrap_or_default(),
        orientation,
        default_scale: default_scale(&lookup_floats(50718)),
    })
}

/// The largest embedded JPEG preview (full-size rendering or thumbnail) of a TIFF based raw file, as its bytes: single
/// strip JPEG directories and `JPEGInterchangeFormat` pointers, without lossless JPEG sensor data.
pub(super) fn preview_jpeg<'a>(tiff: &Tiff<'a>) -> Option<&'a [u8]> {
    preview_jpegs(tiff).into_iter().next()
}

/// Every embedded JPEG of [`preview_jpeg`], largest first.
pub(super) fn preview_jpegs<'a>(tiff: &Tiff<'a>) -> Vec<&'a [u8]> {
    let Ok(ifds) = tiff.all_ifds() else {
        return Vec::new();
    };
    let slice = |offset: u64, len: u64| {
        let offset = usize::try_from(offset).ok()?;
        tiff.data.get(offset..offset.checked_add(usize::try_from(len).ok()?)?)
    };
    let mut found: Vec<(usize, &[u8])> = ifds
        .iter()
        .filter(|i| raw_area(tiff, i).is_none())
        .flat_map(|i| {
            let strip = (matches!(first_uint(tiff, i, 259), Some(6 | 7)) && uints(tiff, i, 273).len() == 1)
                .then(|| slice(first_uint(tiff, i, 273)?, first_uint(tiff, i, 279)?))
                .flatten();
            let interchange = first_uint(tiff, i, 513).and_then(|o| slice(o, first_uint(tiff, i, 514)?));
            let blob = i
                .entries()
                .iter()
                .filter(|e| e.kind == 7 && e.count > 1024)
                .map(|e| tiff.bytes(e))
                .find(|b| b.starts_with(&[0xFF, 0xD8]));
            [strip, interchange, blob]
        })
        .flatten()
        .filter(|bytes| bytes.starts_with(&[0xFF, 0xD8]))
        .filter_map(|bytes| {
            let (marker, w, h, _) = samples::frame_header(bytes)?;
            (marker != 0xC3).then_some((w * h, bytes))
        })
        .collect();
    found.sort_by_key(|&(area, _)| core::cmp::Reverse(area));
    found.dedup_by_key(|(_, bytes)| bytes.as_ptr());
    found.into_iter().map(|(_, bytes)| bytes).collect()
}

/// `DefaultScale` as horizontal and vertical factors; anything unusable means square pixels.
fn default_scale(values: &[f64]) -> [f64; 2] {
    match values {
        [x, y] if x.is_finite() && y.is_finite() && *x > 0.0 && *y > 0.0 && *x <= 16.0 && *y <= 16.0 => [*x, *y],
        _ => [1.0, 1.0],
    }
}
