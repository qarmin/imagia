//! Whole-image JPEG 2000 decoding: JP2 box scan, tiles, inverse component transform, DC level shift, output planes.

use super::{
    codestream::{self, Mct, Siz, corrupt, unsupported},
    jp2,
    tile::{self, Planes},
};
use crate::{ColorType, Image, Result, codecs::DecodeOptions, prelude::*};

/// Channels of the pictures [`decode`] gives: colour and alpha.
const MAX_CHANNELS: usize = 4;

/// Fewer samples are decoded faster than a thread starts.
const MIN_WORKER_SAMPLES: usize = 1 << 14;

/// The contiguous codestream of a JP2 file, or the data itself when it already starts with SOC.
fn codestream_bytes(bytes: &[u8]) -> Result<&[u8]> {
    if bytes.starts_with(&[0xFF, 0x4F]) {
        return Ok(bytes);
    }
    let mut pos = 0;
    while pos + 8 <= bytes.len() {
        let mut length = u32::from_be_bytes(bytes[pos..pos + 4].try_into().expect("4 bytes")) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let mut header = 8;
        if length == 1 {
            let large = bytes
                .get(pos + 8..pos + 16)
                .ok_or_else(|| corrupt("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
            length = u64::from_be_bytes(large.try_into().expect("8 bytes")) as usize;
            header = 16;
        } else if length == 0 {
            length = bytes.len() - pos;
        }
        if length < header {
            return Err(corrupt("invalid box length"));
        }
        let end = pos.saturating_add(length).min(bytes.len());
        if kind == b"jp2c" {
            return Ok(&bytes[pos + header..end]);
        }
        pos = end;
    }
    Err(corrupt("no codestream"))
}

#[derive(Clone)]
struct Component {
    w: usize,
    h: usize,
    samples: Vec<i32>,
}

/// A decoded component or palette column with its subsampling and the shift of signed samples into the unsigned range.
#[derive(Clone)]
struct Channel {
    component: Component,
    dx: usize,
    dy: usize,
    shift: i32,
    /// Bits per sample of this channel; shallower channels are scaled to the deepest one.
    depth: u32,
}

/// The subsampling every component shares (`OpenJPEG` and Kakadu then write the components at their own size), else 1x1.
fn common_subsampling(siz: &Siz) -> (usize, usize) {
    let first = &siz.comps[0];
    if siz.comps.iter().all(|c| (c.dx, c.dy) == (first.dx, first.dy)) {
        (first.dx, first.dy)
    } else {
        (1, 1)
    }
}

/// Origin and size of the picture without its `reduce` finest resolution levels.
fn picture_rect(siz: &Siz, reduce: usize) -> (usize, usize, usize, usize) {
    let (dx, dy) = common_subsampling(siz);
    grid_rect(siz, dx << reduce, dy << reduce)
}

fn grid_rect(siz: &Siz, dx: usize, dy: usize) -> (usize, usize, usize, usize) {
    let (x0, y0) = (siz.x0.div_ceil(dx), siz.y0.div_ceil(dy));
    (x0, y0, siz.x1.div_ceil(dx) - x0, siz.y1.div_ceil(dy) - y0)
}

/// Origin and size of component `c` without its `reduce` finest resolution levels.
fn component_size(siz: &Siz, c: usize, reduce: usize) -> (usize, usize, usize, usize) {
    grid_rect(siz, siz.comps[c].dx << reduce, siz.comps[c].dy << reduce)
}

/// Every value of `row` rounded to the nearest integer (ties to even) plus `shift`. Adding 1.5 * 2^23 leaves no
/// fraction bits, so the FPU does the rounding (exact for magnitudes below 2^22); `round_ties_even` would be a call of
/// `rintf` on baseline x86-64. The check for the whole row keeps the loop free of branches, so it vectorises.
fn round_row(row: &[f32], shift: i32, out: &mut [i32]) {
    const SHIFT: f32 = 12_582_912.0;
    const EXACT_BELOW: f32 = 4_194_304.0;
    if row.iter().fold(true, |exact, v| exact & (v.abs() < EXACT_BELOW)) {
        for (o, &v) in out.iter_mut().zip(row) {
            *o = ((v + SHIFT) - SHIFT) as i32 + shift;
        }
    } else {
        for (o, &v) in out.iter_mut().zip(row) {
            *o = (v.round_ties_even() as i32).saturating_add(shift);
        }
    }
}

fn inverse_mct(planes: &mut Planes) -> Result<()> {
    match planes {
        Planes::Int(p) => {
            if p.len() < 3 {
                return Ok(());
            }
            if p[0].len() != p[1].len() || p[0].len() != p[2].len() {
                return Err(corrupt("component transform needs three equally sized components"));
            }
            for i in 0..p[0].len() {
                let (y, u, v) = (p[0][i], p[1][i], p[2][i]);
                // damaged coefficients may leave the range of i32
                let g = y.wrapping_sub(u.wrapping_add(v) >> 2);
                p[0][i] = v.wrapping_add(g);
                p[1][i] = g;
                p[2][i] = u.wrapping_add(g);
            }
        }
        Planes::Float(p) => {
            if p.len() < 3 || p[0].len() != p[1].len() || p[0].len() != p[2].len() {
                return Err(corrupt("component transform needs three equally sized components"));
            }
            for i in 0..p[0].len() {
                let (y, u, v) = (p[0][i], p[1][i], p[2][i]);
                p[0][i] = y + 1.402 * v;
                p[1][i] = y - 0.344_13 * u - 0.714_14 * v;
                p[2][i] = y + 1.772 * u;
            }
        }
    }
    Ok(())
}

/// What `decode_planes` decodes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Request {
    /// Leave out the finest resolution levels while the image stays at least this large (as far as the levels allow).
    pub fit: Option<(u32, u32)>,
    /// Map the palette of a JP2 file and apply its channel definitions; otherwise the codestream components come out.
    pub resolve_palette: bool,
    /// Refuse images with more channels before decoding them.
    pub max_channels: Option<usize>,
}

/// Full-size planes of one precision in channel order, with what the colour conversion needs.
pub(super) struct Decoded {
    pub width: usize,
    pub height: usize,
    pub precision: u32,
    pub planes: Vec<Vec<u16>>,
    pub jp2: jp2::Jp2,
    /// Three channels whose second one is subsampled while the first is not stretched.
    pub subsampled_chroma: bool,
    /// A palette was left unmapped: the planes are its indices.
    pub palette_left: bool,
}

/// How many resolution levels can be left out while the image stays at least `fit` large, as `hayro-jpeg2000` counts.
fn levels_to_skip(stream: &codestream::Codestream, fit: Option<(u32, u32)>) -> usize {
    let Some((fit_w, fit_h)) = fit else {
        return 0;
    };
    let siz = &stream.siz;
    let skip = |size: usize, fit: u32| {
        size.checked_div(fit as usize)
            .and_then(usize::checked_ilog2)
            .unwrap_or(0)
    };
    let (_, _, width, height) = picture_rect(siz, 0);
    let wanted = skip(width, fit_w).min(skip(height, fit_h)) as usize;
    let available = stream
        .tiles
        .iter()
        .flatten()
        .flat_map(|tile| tile.params.coding.iter().map(|c| c.levels))
        .min()
        .unwrap_or(0);
    wanted.min(available)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let request = Request {
        fit: None,
        resolve_palette: true,
        max_channels: Some(MAX_CHANNELS),
    };
    let Decoded {
        width,
        height,
        precision,
        planes,
        jp2,
        subsampled_chroma,
        ..
    } = decode_planes(bytes, options, request)?;
    let color = match planes.len() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let max = (1i32 << precision) - 1;
    if let Some(inks) = ink_colourspace(&jp2, planes.len()) {
        let rgb = if inks == ENUMCS_YCCK {
            cmyk_to_rgb_planes(&ycck_to_cmyk_planes(&planes, precision, max), max)
        } else {
            cmyk_to_rgb_planes(&planes, max)
        };
        return Image::from_planes(width as u32, height as u32, precision as u8, ColorType::Rgb, &rgb);
    }
    if planes.len() == 3 && (jp2.enumerated_colourspace == Some(ENUMCS_SYCC) || subsampled_chroma) {
        let rgb = sycc_to_rgb_planes(&planes, precision, max);
        return Image::from_planes(width as u32, height as u32, precision as u8, color, &rgb);
    }
    Image::from_planes(width as u32, height as u32, precision as u8, color, &planes)
}

/// How many channels come out and how deep they are, after the palette.
fn channels_and_precision(siz: &Siz, jp2: &jp2::Jp2, max_channels: Option<usize>) -> Result<(usize, u32)> {
    let count = if jp2.palette.is_some() {
        jp2.map.len()
    } else {
        siz.comps.len()
    };
    if count == 0 || max_channels.is_some_and(|max| count > max) {
        return Err(unsupported(format!("{count} components")));
    }
    let palette_precision = jp2
        .palette
        .as_ref()
        .map(|p| p.columns.iter().map(|c| c.0).max().unwrap_or(0));
    let precision = palette_precision.unwrap_or_else(|| siz.comps.iter().map(|c| c.precision).max().unwrap_or(0));
    if !(1..=16).contains(&precision) {
        return Err(unsupported(format!("{precision}-bit samples")));
    }
    Ok((count, precision))
}

/// Size and layout from the headers alone, the same as [`decode`] gives.
pub(crate) fn info(format: crate::Format, bytes: &[u8]) -> Option<crate::Info> {
    let siz = codestream::leading_siz(codestream_bytes(bytes).ok()?)?;
    let jp2 = jp2::parse(bytes).ok()?;
    let (channels, precision) = channels_and_precision(&siz, &jp2, Some(MAX_CHANNELS)).ok()?;
    let (_, _, width, height) = picture_rect(&siz, 0);
    Some(crate::Info {
        format,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        bits: precision as u8,
        channels: if ink_colourspace(&jp2, channels).is_some() {
            ColorType::Rgb.channels()
        } else {
            channels
        },
    })
}

/// `ENUMCS_CMYK` or `ENUMCS_YCCK` when the four channels are inks and not RGB with alpha.
fn ink_colourspace(jp2: &jp2::Jp2, channels: usize) -> Option<u32> {
    let has_alpha = jp2.definitions.iter().any(|d| d.kind == 1 || d.kind == 2);
    jp2.enumerated_colourspace
        .filter(|cs| matches!(*cs, ENUMCS_CMYK | ENUMCS_YCCK) && channels == 4 && !has_alpha)
}

pub(super) fn decode_planes(bytes: &[u8], options: &DecodeOptions, request: Request) -> Result<Decoded> {
    let stream = codestream::parse(codestream_bytes(bytes)?, options.partial)?;
    let siz = &stream.siz;
    let mut jp2 = jp2::parse(bytes)?;
    let palette_left = !request.resolve_palette && jp2.palette.is_some();
    if palette_left {
        jp2.palette = None;
        jp2.map.clear();
        jp2.definitions.clear();
    }
    let (channel_count, precision) = channels_and_precision(siz, &jp2, request.max_channels)?;
    let reduce = levels_to_skip(&stream, request.fit);
    let (common_dx, common_dy) = common_subsampling(siz);
    let (_, top, width, height) = picture_rect(siz, reduce);
    if width == 0 || height == 0 {
        return Err(corrupt("empty component"));
    }
    options.limits.check(
        width as u32,
        height as u32,
        channel_count,
        if precision <= 8 { 1 } else { 2 },
    )?;
    let mut comps: Vec<Component> = (0..siz.comps.len())
        .map(|c| {
            let (_, _, w, h) = component_size(siz, c, reduce);
            let fill = if options.partial && !siz.comps[c].signed {
                1i32 << siz.comps[c].precision.saturating_sub(1)
            } else {
                0
            };
            Component {
                w,
                h,
                samples: vec![fill; w * h],
            }
        })
        .collect();
    let workers = crate::threading::resolve(options.threads);
    let work: Vec<_> = stream
        .tiles
        .iter()
        .enumerate()
        .filter_map(|(index, tile)| tile.as_ref().map(|t| (index, t)))
        .collect();
    let inner_threads = (workers / work.len().clamp(1, workers.max(1))).max(1);
    let mut bad_tiles: Vec<bool> = stream
        .tiles
        .iter()
        .map(|tile| tile.as_ref().is_none_or(|t| t.truncated))
        .collect();
    let tile_samples = siz
        .tile_w
        .min(siz.x1 - siz.x0)
        .saturating_mul(siz.tile_h.min(siz.y1 - siz.y0))
        .saturating_mul(siz.comps.len());
    let tiles_per_worker = MIN_WORKER_SAMPLES.div_ceil(tile_samples.max(1));
    // Batches of a few tiles per worker bound the memory of decoded tiles that wait to be placed.
    for batch in work.chunks(workers.max(1) * tiles_per_worker) {
        let batch_workers = workers.min(batch.len().div_ceil(tiles_per_worker));
        let decoded_tiles = crate::threading::map_parallel(batch, batch_workers, |&(index, tile)| {
            let mut decoded = tile::decode_tile(
                siz,
                index,
                &tile.params,
                &tile.data,
                tile.packed.as_deref(),
                tile.truncated || options.partial,
                reduce,
                inner_threads,
            )?;
            let array = tile.params.global.mct == Mct::Array && tile.params.multi.has_stages();
            match tile.params.global.mct {
                Mct::Part1 => inverse_mct(&mut decoded.planes)?,
                Mct::Array if array => tile.params.multi.inverse(&mut decoded.planes)?,
                _ => {}
            }
            Ok::<_, crate::Error>((decoded, array))
        });
        for (&(index, _), decoded) in batch.iter().zip(decoded_tiles) {
            // An array transform brings its own offsets instead of the DC level shift (as OpenJPEG decodes it).
            let (decoded, array) = match decoded {
                Ok(tile) => tile,
                Err(_) if options.partial => {
                    bad_tiles[index] = true;
                    continue;
                }
                Err(e) => return Err(e),
            };
            for (c, info) in siz.comps.iter().enumerate() {
                let rect = (
                    decoded.rect.0.div_ceil(info.dx << reduce),
                    decoded.rect.1.div_ceil(info.dy << reduce),
                    decoded.rect.2.div_ceil(info.dx << reduce),
                    decoded.rect.3.div_ceil(info.dy << reduce),
                );
                let (ox, oy, _, _) = component_size(siz, c, reduce);
                let tw = rect.2 - rect.0;
                let shift = if info.signed || array {
                    0
                } else {
                    1i32 << (info.precision - 1)
                };
                let component = &mut comps[c];
                for y in 0..rect.3 - rect.1 {
                    let start = (rect.1 - oy + y) * component.w + (rect.0 - ox);
                    let target = &mut component.samples[start..start + tw];
                    match &decoded.planes {
                        Planes::Int(p) => {
                            for (t, &v) in target.iter_mut().zip(&p[c][y * tw..(y + 1) * tw]) {
                                *t = v.saturating_add(shift);
                            }
                        }
                        Planes::Float(p) => {
                            round_row(&p[c][y * tw..(y + 1) * tw], shift, target);
                        }
                    }
                }
            }
        }
    }
    if options.partial
        && let Some(first) = bad_tiles.iter().position(|&bad| bad)
    {
        let tile_top = siz.tile_y0 + first / siz.tiles_across() * siz.tile_h;
        crate::report::record_rows(tile_top.max(siz.y0).div_ceil(common_dy << reduce) - top, height);
    }
    let max = (1i32 << precision) - 1;
    let mut channels: Vec<Channel> = comps
        .into_iter()
        .zip(&siz.comps)
        .map(|(component, info)| Channel {
            component,
            dx: info.dx / common_dx,
            dy: info.dy / common_dy,
            shift: if info.signed { 1i32 << (info.precision - 1) } else { 0 },
            depth: info.precision,
        })
        .collect();
    if let Some(palette) = &jp2.palette {
        channels = jp2
            .map
            .iter()
            .map(|m| {
                let source = channels
                    .get(m.component)
                    .ok_or_else(|| corrupt("cmap component outside the codestream"))?;
                let Some(column) = m.palette_column else {
                    return Ok(source.clone());
                };
                let &(depth, signed) = palette
                    .columns
                    .get(column)
                    .ok_or_else(|| corrupt("cmap palette column"))?;
                let samples = source
                    .component
                    .samples
                    .iter()
                    .map(|&v| {
                        palette.values[v.saturating_add(source.shift).clamp(0, palette.entries as i32 - 1) as usize
                            * palette.columns.len()
                            + column]
                    })
                    .collect();
                Ok(Channel {
                    component: Component {
                        w: source.component.w,
                        h: source.component.h,
                        samples,
                    },
                    dx: source.dx,
                    dy: source.dy,
                    shift: if signed { 1i32 << (depth - 1) } else { 0 },
                    depth,
                })
            })
            .collect::<Result<_>>()?;
    }
    if !jp2.definitions.is_empty() {
        let mut order: Vec<usize> = (0..channels.len()).collect();
        jp2::reorder_channels(&jp2.definitions, &mut order);
        channels = order.into_iter().map(|i| channels[i].clone()).collect();
    }
    let planes = crate::threading::map_parallel(&channels, workers, |channel| {
        let component = &channel.component;
        if component.w == 0 || component.h == 0 {
            return Err(corrupt("empty component"));
        }
        if channel.dx == 1
            && channel.dy == 1
            && channel.depth >= precision
            && component.w == width
            && component.h == height
        {
            let shift = channel.shift;
            return Ok(component
                .samples
                .iter()
                .map(|&v| v.saturating_add(shift).clamp(0, max) as u16)
                .collect());
        }
        let mut plane = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = (y / channel.dy).min(component.h - 1) * component.w;
            for x in 0..width {
                let v = component.samples[row + (x / channel.dx).min(component.w - 1)].saturating_add(channel.shift);
                plane.push(if channel.depth < precision {
                    let own_max = (1i64 << channel.depth) - 1;
                    ((i64::from(v).clamp(0, own_max) * i64::from(max) + own_max / 2) / own_max) as u16
                } else {
                    v.clamp(0, max) as u16
                });
            }
        }
        Ok(plane)
    })
    .into_iter()
    .collect::<Result<Vec<Vec<u16>>>>()?;
    Ok(Decoded {
        width,
        height,
        precision,
        subsampled_chroma: chroma_subsampled(&channels),
        planes,
        jp2,
        palette_left,
    })
}

/// `opj_decompress` treats three components with subsampled chroma as sYCC whatever the colour specification says.
fn chroma_subsampled(channels: &[Channel]) -> bool {
    channels.len() == 3 && channels[0].dx == channels[0].dy && channels[1].dx != 1
}

pub(super) const ENUMCS_SYCC: u32 = 18;
pub(super) const ENUMCS_YCCK: u32 = 13;
pub(super) const ENUMCS_CMYK: u32 = 12;

/// Inks are subtractive: `r = (1 - c) * (1 - k)`, the conversion `OpenJPEG`'s `opj_decompress` applies to CMYK files.
fn cmyk_to_rgb_planes(planes: &[Vec<u16>], max: i32) -> Vec<Vec<u16>> {
    let k = &planes[3];
    (0..3)
        .map(|ink| {
            let inks = planes[ink].iter().zip(k);
            inks.map(|(&c, &k)| ((max - i32::from(c)) * (max - i32::from(k)) / max) as u16)
                .collect()
        })
        .collect()
}

/// YCbCr of the first three channels to inks (the sYCC conversion inverted), K kept.
pub(super) fn ycck_to_cmyk_planes(planes: &[Vec<u16>], precision: u32, max: i32) -> Vec<Vec<u16>> {
    let mut cmyk = sycc_to_rgb_planes(&planes[..3], precision, max);
    for plane in &mut cmyk {
        for v in plane.iter_mut() {
            *v = (max - i32::from(*v)) as u16;
        }
    }
    cmyk.push(planes[3].clone());
    cmyk
}

/// Full-range YCbCr (JFIF matrix) to RGB with the truncation of `OpenJPEG`'s `sycc_to_rgb`.
pub(super) fn sycc_to_rgb_planes(planes: &[Vec<u16>], precision: u32, max: i32) -> Vec<Vec<u16>> {
    let offset = 1i32 << (precision - 1);
    let mut out: Vec<Vec<u16>> = (0..3).map(|_| Vec::with_capacity(planes[0].len())).collect();
    for ((&y, &cb), &cr) in planes[0].iter().zip(&planes[1]).zip(&planes[2]) {
        let (y, cb, cr) = (i32::from(y), i32::from(cb) - offset, i32::from(cr) - offset);
        let r = y + (1.402 * cr as f32) as i32;
        let g = y - (0.344 * cb as f32 + 0.714 * cr as f32) as i32;
        let b = y + (1.772 * cb as f32) as i32;
        for (plane, v) in out.iter_mut().zip([r, g, b]) {
            plane.push(v.clamp(0, max) as u16);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_rounded_to_even_and_huge_values_stay_huge() {
        let small = [-2.5, -1.5, -0.5, 0.49, 0.5, 1.5, 2.5, 4_194_303.5, 127.501];
        let mut out = [0; 9];
        round_row(&small, 128, &mut out);
        assert_eq!(out, [126, 126, 128, 128, 128, 130, 130, 4_194_432, 256]);
        // one large value sends the whole row down the other path, with the same results
        let mut out = [0; 10];
        round_row(
            &[-2.5, -1.5, -0.5, 0.49, 0.5, 1.5, 2.5, 4_194_303.5, 127.501, 5e6],
            128,
            &mut out,
        );
        assert_eq!(out, [126, 126, 128, 128, 128, 130, 130, 4_194_432, 256, 5_000_128]);
        let mut out = [0; 3];
        round_row(&[1e30, -1e30, 0.0], 128, &mut out);
        assert_eq!(out, [i32::MAX, i32::MIN + 128, 128]);
    }
}
