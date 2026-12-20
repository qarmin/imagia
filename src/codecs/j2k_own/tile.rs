//! One tile of a JPEG 2000 codestream: geometry of resolutions, subbands, precincts and code blocks (T.800 annex B),
//! the packets in progression order (tier-2), code-block decoding, dequantisation and the inverse wavelet transform.

use super::{
    codestream::{Coding, Global, Params, Quant, Siz, corrupt, unsupported},
    dwt, ht_dec,
    t1::{self, Orientation},
    tagtree::{HeaderBits, TagTree},
};
use crate::{Result, prelude::*};

pub(super) type Rect = (usize, usize, usize, usize);

fn ceil_div(a: usize, b: usize) -> usize {
    a.div_ceil(b)
}

fn ceil_shift(a: usize, n: usize) -> usize {
    (a + (1usize << n) - 1) >> n
}

struct CodeBlock {
    rect: Rect,
    included: bool,
    zero_planes: u32,
    passes: u32,
    lblock: u32,
    segments: Vec<Vec<u8>>,
}

struct PrecinctBand {
    blocks: Vec<CodeBlock>,
    across: usize,
    down: usize,
    inclusion: TagTree,
    zero_planes: TagTree,
}

struct Precinct {
    bands: Vec<PrecinctBand>,
}

struct Band {
    orientation: Orientation,
    rect: Rect,
    /// Magnitude bit planes before the zero-bit-plane count is subtracted (guard bits + exponent - 1).
    max_planes: i32,
    /// Quantiser step of the irreversible path (including the band gain).
    step: f32,
}

struct Resolution {
    rect: Rect,
    ppx: usize,
    ppy: usize,
    across: usize,
    down: usize,
    bands: Vec<Band>,
    precincts: Vec<Precinct>,
}

struct TileComponent {
    rect: Rect,
    dx: usize,
    dy: usize,
    levels: usize,
    reversible: bool,
    style: u8,
    roi: u32,
    resolutions: Vec<Resolution>,
}

/// The part of a resolution the progression orders need: its rectangle and precinct grid.
#[derive(Clone, Copy)]
pub(super) struct ResolutionGrid {
    pub rect: Rect,
    pub ppx: usize,
    pub ppy: usize,
    pub across: usize,
    pub down: usize,
}

/// The precinct geometry of one tile component, shared by the packet order of the decoder and the encoder.
#[derive(Clone)]
pub(super) struct ComponentGrid {
    pub dx: usize,
    pub dy: usize,
    pub levels: usize,
    pub resolutions: Vec<ResolutionGrid>,
}

impl ComponentGrid {
    /// `precincts` holds the precinct size exponents (x, y) of every resolution.
    pub(super) fn new(tc: Rect, (dx, dy): (usize, usize), levels: usize, precincts: &[(usize, usize)]) -> Self {
        let resolutions = (0..=levels)
            .map(|r| {
                let shift = levels - r;
                let rect = (
                    ceil_shift(tc.0, shift),
                    ceil_shift(tc.1, shift),
                    ceil_shift(tc.2, shift),
                    ceil_shift(tc.3, shift),
                );
                let (ppx, ppy) = precincts[r];
                let across = if rect.2 > rect.0 {
                    ceil_shift(rect.2, ppx) - (rect.0 >> ppx)
                } else {
                    0
                };
                let down = if rect.3 > rect.1 {
                    ceil_shift(rect.3, ppy) - (rect.1 >> ppy)
                } else {
                    0
                };
                ResolutionGrid {
                    rect,
                    ppx,
                    ppy,
                    across,
                    down,
                }
            })
            .collect();
        Self {
            dx,
            dy,
            levels,
            resolutions,
        }
    }
}

fn band_rect(tc: Rect, nb: usize, xob: usize, yob: usize) -> Rect {
    let edge = |v: usize, ob: usize| -> usize {
        let half = if nb == 0 { 0 } else { (1usize << (nb - 1)) * ob };
        ceil_shift(v.saturating_sub(half), nb)
    };
    (edge(tc.0, xob), edge(tc.1, yob), edge(tc.2, xob), edge(tc.3, yob))
}

fn build_component(
    tc: Rect,
    dx: usize,
    dy: usize,
    precision: u32,
    coding: &Coding,
    quant: &Quant,
    roi: u32,
) -> Result<TileComponent> {
    let levels = coding.levels;
    if coding.reversible != (quant.style == 0) {
        return Err(unsupported(
            "irreversible transform without quantisation or reversible with it",
        ));
    }
    let grid = ComponentGrid::new(tc, (dx, dy), levels, &coding.precincts);
    let mut resolutions = Vec::with_capacity(levels + 1);
    for r in 0..=levels {
        let ResolutionGrid {
            rect,
            ppx,
            ppy,
            across,
            down,
        } = grid.resolutions[r];
        let descriptors: Vec<(Orientation, usize, usize, usize)> = if r == 0 {
            vec![(Orientation::Ll, 0, 0, levels)]
        } else {
            let nb = levels - r + 1;
            vec![
                (Orientation::Hl, 1, 0, nb),
                (Orientation::Lh, 0, 1, nb),
                (Orientation::Hh, 1, 1, nb),
            ]
        };
        let mut bands = Vec::new();
        for (k, &(orientation, xob, yob, nb)) in descriptors.iter().enumerate() {
            let index = if r == 0 { 0 } else { 1 + 3 * (r - 1) + k };
            let (exponent, mantissa) = if quant.style == 1 {
                let (e0, m0) = quant.steps[0];
                (e0 as i32 - (levels as i32 - nb as i32), m0)
            } else {
                let (e, m) = *quant
                    .steps
                    .get(index)
                    .ok_or_else(|| corrupt("fewer quantisation steps than subbands"))?;
                (e as i32, m)
            };
            // the wavelet scales the high-pass by 1/K, so the band gain (log2 of 1, 2, 2, 4) belongs to R_b (T.800 E.1.1)
            let gain = match orientation {
                Orientation::Ll => 0,
                Orientation::Hh => 2,
                _ => 1,
            };
            let step = if quant.style == 0 {
                1.0
            } else {
                2f32.powi(precision as i32 + gain - exponent) * (1.0 + mantissa as f32 / 2048.0)
            };
            bands.push(Band {
                orientation,
                rect: band_rect(tc, nb, xob, yob),
                max_planes: quant.guard as i32 + exponent - 1 + roi as i32,
                step,
            });
        }
        let mut precincts = Vec::with_capacity(across * down);
        let (band_ppx, band_ppy) = if r == 0 {
            (ppx, ppy)
        } else {
            (ppx.saturating_sub(1), ppy.saturating_sub(1))
        };
        for py in 0..down {
            for px in 0..across {
                let mut precinct_bands = Vec::new();
                for band in &bands {
                    let gx0 = rect.0 >> ppx;
                    let gy0 = rect.1 >> ppy;
                    let (x0, x1) = (
                        band.rect.0.max((gx0 + px) << band_ppx),
                        band.rect.2.min((gx0 + px + 1) << band_ppx),
                    );
                    let (y0, y1) = (
                        band.rect.1.max((gy0 + py) << band_ppy),
                        band.rect.3.min((gy0 + py + 1) << band_ppy),
                    );
                    let (cw, ch) = (coding.cb_w_exp.min(band_ppx), coding.cb_h_exp.min(band_ppy));
                    let mut blocks = Vec::new();
                    let (mut nbw, mut nbh) = (0, 0);
                    if x1 > x0 && y1 > y0 {
                        let (bx0, bx1) = (x0 >> cw, ceil_shift(x1, cw));
                        let (by0, by1) = (y0 >> ch, ceil_shift(y1, ch));
                        nbw = bx1 - bx0;
                        nbh = by1 - by0;
                        for by in by0..by1 {
                            for bx in bx0..bx1 {
                                blocks.push(CodeBlock {
                                    rect: (
                                        x0.max(bx << cw),
                                        y0.max(by << ch),
                                        x1.min((bx + 1) << cw),
                                        y1.min((by + 1) << ch),
                                    ),
                                    included: false,
                                    zero_planes: 0,
                                    passes: 0,
                                    lblock: 3,
                                    segments: Vec::new(),
                                });
                            }
                        }
                    }
                    precinct_bands.push(PrecinctBand {
                        blocks,
                        across: nbw,
                        down: nbh,
                        inclusion: TagTree::new(nbw, nbh),
                        zero_planes: TagTree::new(nbw, nbh),
                    });
                }
                precincts.push(Precinct { bands: precinct_bands });
            }
        }
        resolutions.push(Resolution {
            rect,
            ppx,
            ppy,
            across,
            down,
            bands,
            precincts,
        });
    }
    Ok(TileComponent {
        rect: tc,
        dx,
        dy,
        levels,
        reversible: coding.reversible,
        style: coding.style,
        roi,
        resolutions,
    })
}

/// The packets of the tile as (layer, resolution, component, precinct): in the order of COD, or volume by volume for progression order changes (a packet is sent once).
fn packet_order(
    global: &Global,
    tile: Rect,
    comps: &[TileComponent],
    data_len: usize,
) -> Vec<(usize, usize, usize, usize)> {
    // every packet takes a byte and layer `l` follows at least `l` packets, so later layers are unreachable (bounds the list for hostile layer counts)
    let layers = global.layers.min(data_len.max(1));
    let max_res = comps.iter().map(|c| c.levels + 1).max().unwrap_or(0);
    let grids: Vec<ComponentGrid> = comps
        .iter()
        .map(|c| ComponentGrid {
            dx: c.dx,
            dy: c.dy,
            levels: c.levels,
            resolutions: c
                .resolutions
                .iter()
                .map(|r| ResolutionGrid {
                    rect: r.rect,
                    ppx: r.ppx,
                    ppy: r.ppy,
                    across: r.across,
                    down: r.down,
                })
                .collect(),
        })
        .collect();
    let comps = &grids[..];
    if global.poc.is_empty() {
        return volume_order(global.progression, 0..max_res, 0..comps.len(), layers, tile, comps);
    }
    let mut seen = crate::collections::HashSet::new();
    let mut order = Vec::new();
    for v in &global.poc {
        let volume = volume_order(
            v.progression,
            v.res0..v.res1.min(max_res),
            v.comp0..v.comp1.min(comps.len()),
            v.layer1.min(layers),
            tile,
            comps,
        );
        order.extend(volume.into_iter().filter(|packet| seen.insert(*packet)));
    }
    order
}

/// The packets of the resolutions `res`, components `comp` and the first `layers` layers in one progression order.
pub(super) fn volume_order(
    progression: u8,
    res: core::ops::Range<usize>,
    comp: core::ops::Range<usize>,
    layers: usize,
    tile: Rect,
    comps: &[ComponentGrid],
) -> Vec<(usize, usize, usize, usize)> {
    let mut order = Vec::new();
    let count = |c: usize, r: usize| comps[c].resolutions[r].across * comps[c].resolutions[r].down;
    match progression {
        0 => {
            for l in 0..layers {
                for r in res.clone() {
                    for c in comp.clone() {
                        if r <= comps[c].levels {
                            order.extend((0..count(c, r)).map(|k| (l, r, c, k)));
                        }
                    }
                }
            }
        }
        1 => {
            for r in res {
                for l in 0..layers {
                    for c in comp.clone() {
                        if r <= comps[c].levels {
                            order.extend((0..count(c, r)).map(|k| (l, r, c, k)));
                        }
                    }
                }
            }
        }
        progression => {
            let mut step_x = usize::MAX;
            let mut step_y = usize::MAX;
            for tc in comps {
                for (r, res) in tc.resolutions.iter().enumerate() {
                    let shift = tc.levels - r;
                    step_x = step_x.min(tc.dx << (res.ppx + shift).min(40));
                    step_y = step_y.min(tc.dy << (res.ppy + shift).min(40));
                }
            }
            let positions: Vec<(usize, usize)> = {
                let mut v = Vec::new();
                let mut y = tile.1;
                while y < tile.3 {
                    let mut x = tile.0;
                    while x < tile.2 {
                        v.push((x, y));
                        x = (x / step_x + 1) * step_x;
                    }
                    y = (y / step_y + 1) * step_y;
                }
                v
            };
            // precinct index of component `c` at resolution `r` when (x, y) starts one
            let start = |c: usize, r: usize, x: usize, y: usize| -> Option<usize> {
                let tc = &comps[c];
                if r > tc.levels {
                    return None;
                }
                let res = &tc.resolutions[r];
                if res.across * res.down == 0 {
                    return None;
                }
                let shift = tc.levels - r;
                let y_ok = y.is_multiple_of(tc.dy << (res.ppy + shift))
                    || (y == tile.1 && !(res.rect.1 << shift).is_multiple_of(1usize << (res.ppy + shift)));
                let x_ok = x.is_multiple_of(tc.dx << (res.ppx + shift))
                    || (x == tile.0 && !(res.rect.0 << shift).is_multiple_of(1usize << (res.ppx + shift)));
                if !x_ok || !y_ok {
                    return None;
                }
                let px = (ceil_div(x, tc.dx << shift) >> res.ppx).checked_sub(res.rect.0 >> res.ppx)?;
                let py = (ceil_div(y, tc.dy << shift) >> res.ppy).checked_sub(res.rect.1 >> res.ppy)?;
                (px < res.across && py < res.down).then_some(py * res.across + px)
            };
            match progression {
                2 => {
                    for r in res {
                        for &(x, y) in &positions {
                            for c in comp.clone() {
                                if let Some(k) = start(c, r, x, y) {
                                    order.extend((0..layers).map(|l| (l, r, c, k)));
                                }
                            }
                        }
                    }
                }
                3 => {
                    for &(x, y) in &positions {
                        for c in comp.clone() {
                            for r in res.clone() {
                                if let Some(k) = start(c, r, x, y) {
                                    order.extend((0..layers).map(|l| (l, r, c, k)));
                                }
                            }
                        }
                    }
                }
                _ => {
                    for c in comp {
                        for &(x, y) in &positions {
                            for r in res.clone() {
                                if let Some(k) = start(c, r, x, y) {
                                    order.extend((0..layers).map(|l| (l, r, c, k)));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    order
}

fn passes_count(bits: &mut HeaderBits<'_>) -> Option<u32> {
    if !bits.bit()? {
        return Some(1);
    }
    if !bits.bit()? {
        return Some(2);
    }
    let v = bits.bits(2)?;
    if v != 3 {
        return Some(3 + v);
    }
    let v = bits.bits(5)?;
    if v != 31 {
        return Some(6 + v);
    }
    Some(37 + bits.bits(7)?)
}

/// Reads one packet at `data[pos..]` and returns the position after it.
fn read_packet(
    data: &[u8],
    mut pos: usize,
    packed: Option<(&[u8], &mut usize)>,
    global: &Global,
    layer: usize,
    style: u8,
    precinct: &mut Precinct,
) -> Result<usize> {
    if global.sop && data.get(pos..pos + 2) == Some(&[0xFF, 0x91]) {
        pos += 6;
    }
    let (header_data, header_at) = match &packed {
        Some((headers, at)) => (*headers, **at),
        None => (data, pos),
    };
    let rest = header_data
        .get(header_at..)
        .ok_or_else(|| corrupt("packet past the end of the tile data").with_kind(crate::ErrorKind::Truncated))?;
    let mut bits = HeaderBits::new(rest);
    let truncated = || corrupt("truncated packet header").with_kind(crate::ErrorKind::Truncated);
    let mut contributions: Vec<(usize, usize, Vec<(usize, usize)>)> = Vec::new();
    if bits.bit().ok_or_else(truncated)? {
        for (b, band) in precinct.bands.iter_mut().enumerate() {
            for index in 0..band.blocks.len() {
                let (bx, by) = (index % band.across, index / band.across);
                let included = if band.blocks[index].included {
                    bits.bit().ok_or_else(truncated)?
                } else {
                    band.inclusion
                        .decode(&mut bits, bx, by, layer as u32 + 1)
                        .ok_or_else(truncated)?
                };
                if !included {
                    continue;
                }
                if !band.blocks[index].included {
                    let mut threshold = 1;
                    loop {
                        if band
                            .zero_planes
                            .decode(&mut bits, bx, by, threshold)
                            .ok_or_else(truncated)?
                        {
                            break;
                        }
                        threshold += 1;
                        if threshold > 80 {
                            return Err(corrupt("zero bit-plane count out of range"));
                        }
                    }
                    let block = &mut band.blocks[index];
                    block.zero_planes = threshold - 1;
                    block.included = true;
                }
                let passes = passes_count(&mut bits).ok_or_else(truncated)?;
                let block = &mut band.blocks[index];
                if style & t1::STYLE_HT != 0 && block.passes + passes > 3 {
                    return Err(unsupported("high-throughput code-blocks with several coding pass sets"));
                }
                while bits.bit().ok_or_else(truncated)? {
                    block.lblock += 1;
                    if block.lblock > 32 {
                        return Err(corrupt("code-block length indicator out of range"));
                    }
                }
                let mut lengths = Vec::new();
                let mut left = passes;
                while left > 0 {
                    let (segment, room) = t1::segment_of(block.passes, style);
                    let take = left.min(room);
                    let length_bits = block.lblock + take.ilog2();
                    let length = bits.bits(length_bits.min(32)).ok_or_else(truncated)? as usize;
                    lengths.push((segment, length));
                    block.passes += take;
                    left -= take;
                }
                contributions.push((b, index, lengths));
            }
        }
    }
    let mut header_end = header_at + bits.align();
    if global.eph && header_data.get(header_end..header_end + 2) == Some(&[0xFF, 0x92]) {
        header_end += 2;
    }
    match packed {
        Some((_, at)) => *at = header_end,
        None => pos = header_end,
    }
    for (b, index, lengths) in contributions {
        let block = &mut precinct.bands[b].blocks[index];
        for (segment, length) in lengths {
            let chunk = data.get(pos..pos + length).ok_or_else(|| {
                corrupt("code-block data past the end of the tile").with_kind(crate::ErrorKind::Truncated)
            })?;
            if block.segments.len() <= segment {
                block.segments.resize(segment + 1, Vec::new());
            }
            block.segments[segment].extend_from_slice(chunk);
            pos += length;
        }
    }
    Ok(pos)
}

trait Sample: Copy + Default {
    fn inverse(plane: &mut [Self], w: usize, h: usize, parity: (usize, usize), threads: usize);
    fn dequantise(q: i32, band: &Band) -> Self;
}

impl Sample for i32 {
    fn inverse(plane: &mut [Self], w: usize, h: usize, parity: (usize, usize), threads: usize) {
        dwt::inverse_53_2d(plane, w, h, parity, threads);
    }

    fn dequantise(q: i32, _band: &Band) -> Self {
        q / 2
    }
}

impl Sample for f32 {
    fn inverse(plane: &mut [Self], w: usize, h: usize, parity: (usize, usize), threads: usize) {
        dwt::inverse_97_2d(plane, w, h, parity, threads);
    }

    fn dequantise(q: i32, band: &Band) -> Self {
        if q == 0 {
            0.0
        } else {
            let magnitude = q.unsigned_abs() as Self * 0.5 * band.step;
            if q < 0 { -magnitude } else { magnitude }
        }
    }
}

/// Decodes every code block of the component and runs the inverse wavelet transform; the plane is the size of the
/// tile-component.
fn reconstruct<T: Sample>(tc: &TileComponent, reduce: usize, threads: usize) -> Vec<T> {
    let mut ll: Vec<T> = Vec::new();
    let kept = tc.resolutions.len() - reduce.min(tc.resolutions.len() - 1);
    for (r, res) in tc.resolutions.iter().take(kept).enumerate() {
        let mut band_planes: Vec<Vec<T>> = res
            .bands
            .iter()
            .map(|b| vec![T::default(); (b.rect.2 - b.rect.0) * (b.rect.3 - b.rect.1)])
            .collect();
        let jobs: Vec<(usize, &CodeBlock)> = res
            .precincts
            .iter()
            .flat_map(|precinct| precinct.bands.iter().enumerate())
            .flat_map(|(b, pband)| pband.blocks.iter().map(move |block| (b, block)))
            .filter(|(b, block)| block.passes > 0 && res.bands[*b].max_planes - block.zero_planes as i32 > 0)
            .collect();
        let job_threads = if jobs.len() >= 4 { threads } else { 1 };
        let decoded = crate::threading::map_parallel(&jobs, job_threads, |&(b, block)| {
            let band = &res.bands[b];
            let planes = band.max_planes - block.zero_planes as i32;
            let (w, h) = (block.rect.2 - block.rect.0, block.rect.3 - block.rect.1);
            let segments: Vec<&[u8]> = block.segments.iter().map(Vec::as_slice).collect();
            let mut values = if tc.style & t1::STYLE_HT != 0 {
                ht_dec::decode_block_half(
                    &segments,
                    w,
                    h,
                    planes as u32,
                    block.passes,
                    tc.style & t1::STYLE_CAUSAL != 0,
                )
                .unwrap_or_else(|| vec![0; w * h])
            } else {
                t1::decode_block_half(&segments, w, h, band.orientation, tc.style, planes as u32, block.passes)
            };
            if tc.roi > 0 {
                for v in &mut values {
                    let magnitude = v.unsigned_abs();
                    if magnitude.checked_shr(tc.roi + 1).unwrap_or(0) != 0 {
                        *v = (magnitude >> tc.roi) as i32 * v.signum();
                    }
                }
            }
            values
        });
        for (&(b, block), values) in jobs.iter().zip(&decoded) {
            let band = &res.bands[b];
            let band_w = band.rect.2 - band.rect.0;
            let (w, h) = (block.rect.2 - block.rect.0, block.rect.3 - block.rect.1);
            for (y, row) in values.chunks_exact(w.max(1)).enumerate().take(h) {
                let at = (block.rect.1 - band.rect.1 + y) * band_w + (block.rect.0 - band.rect.0);
                for (target, &q) in band_planes[b][at..at + w].iter_mut().zip(row) {
                    *target = T::dequantise(q, band);
                }
            }
        }
        let (w, h) = (res.rect.2 - res.rect.0, res.rect.3 - res.rect.1);
        if r == 0 {
            ll = band_planes.swap_remove(0);
            continue;
        }
        let parity = (res.rect.0 & 1, res.rect.1 & 1);
        let [hl, lh, hh] = [&band_planes[0], &band_planes[1], &band_planes[2]];
        let mut plane = dwt::interleave(w, h, parity, &ll, hl, lh, hh);
        T::inverse(&mut plane, w, h, parity, threads);
        ll = plane;
    }
    ll
}

/// Decoded samples of one tile: integer planes for the reversible path, float planes for the irreversible one.
pub(super) enum Planes {
    Int(Vec<Vec<i32>>),
    Float(Vec<Vec<f32>>),
}

pub(super) struct DecodedTile {
    pub rect: Rect,
    pub planes: Planes,
}

/// Decodes tile number `index` of the grid described by `siz` from its concatenated tile-part data, without its
/// `reduce` finest resolution levels (the planes are then `2^reduce` times smaller; `rect` stays in full resolution).
#[allow(clippy::too_many_arguments, reason = "the tile, its data and how far to decode it")]
pub(super) fn decode_tile(
    siz: &Siz,
    index: usize,
    params: &Params,
    data: &[u8],
    packed: Option<&[u8]>,
    truncated: bool,
    reduce: usize,
    threads: usize,
) -> Result<DecodedTile> {
    let across = siz.tiles_across();
    let (p, q) = (index % across, index / across);
    let rect: Rect = (
        (siz.tile_x0 + p * siz.tile_w).max(siz.x0),
        (siz.tile_y0 + q * siz.tile_h).max(siz.y0),
        (siz.tile_x0 + (p + 1) * siz.tile_w).min(siz.x1),
        (siz.tile_y0 + (q + 1) * siz.tile_h).min(siz.y1),
    );
    let samples = (rect.2 - rect.0) * (rect.3 - rect.1) * siz.comps.len();
    let threads = if samples >= crate::threading::MIN_PARALLEL_BYTES / 4 {
        threads
    } else {
        1
    };
    let mut comps = Vec::with_capacity(siz.comps.len());
    for (c, info) in siz.comps.iter().enumerate() {
        let tc = (
            ceil_div(rect.0, info.dx),
            ceil_div(rect.1, info.dy),
            ceil_div(rect.2, info.dx),
            ceil_div(rect.3, info.dy),
        );
        let (coding, quant) = (&params.coding[c], &params.quant[c]);
        comps.push(build_component(
            tc,
            info.dx,
            info.dy,
            info.precision,
            coding,
            quant,
            params.roi[c],
        )?);
    }
    let reversible = comps.iter().all(|c| c.reversible);
    let order = packet_order(&params.global, rect, &comps, data.len());
    let mut pos = 0;
    let mut header_pos = 0;
    for (layer, r, c, k) in order {
        if pos >= data.len() {
            break;
        }
        let style = comps[c].style;
        let precinct = &mut comps[c].resolutions[r].precincts[k];
        match read_packet(
            data,
            pos,
            packed.map(|p| (p, &mut header_pos)),
            &params.global,
            layer,
            style,
            precinct,
        ) {
            Ok(next) => pos = next,
            Err(_) if truncated => break,
            Err(e) => return Err(e),
        }
    }
    let outer = crate::threading::resolve(threads).min(comps.len()).max(1);
    let inner = (crate::threading::resolve(threads) / outer).max(1);
    let planes = if reversible {
        Planes::Int(crate::threading::map_parallel(&comps, outer, |tc| {
            reconstruct::<i32>(tc, reduce, inner)
        }))
    } else {
        Planes::Float(crate::threading::map_parallel(&comps, outer, |tc| {
            if tc.reversible {
                reconstruct::<i32>(tc, reduce, inner)
                    .into_iter()
                    .map(|v| v as f32)
                    .collect()
            } else {
                reconstruct::<f32>(tc, reduce, inner)
            }
        }))
    };
    Ok(DecodedTile { rect, planes })
}
