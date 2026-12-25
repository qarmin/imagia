//! JPEG 2000 encoder (5/3 or 9/7 wavelet, MQ or HT block coder, tiles, layers, progression orders, precincts). Shares the
//! geometry conventions of `tile.rs` (precinct size 2^15 unless asked, blocks aligned to the origin).

use super::{
    dwt, ht_enc,
    mq::SegmentEnd,
    t1::{self, Orientation},
    t1_fast,
    tile::{ComponentGrid, Rect, ResolutionGrid, volume_order},
};
use crate::{Error, Result, TilePartSplit, prelude::*, sync::Mutex};

mod bits;
mod header;
mod packet;
mod rd;

const MAX_PRECINCT_EXPONENT: u8 = 15;
const MAX_TILE_PARTS: usize = 255;
/// SOT segment and SOD marker.
const TILE_PART_HEADER_BYTES: usize = 14;
const END_MARKER_BYTES: usize = 2;

use header::{Header, band_norm, main_header, max_planes, step_parameters};
use packet::{BandState, packet};

#[derive(Default)]
struct EncodedBlock {
    segments: Vec<Vec<u8>>,
    passes: u32,
    zero_planes: u32,
    numbps: u32,
    /// Per pass: bytes of its codeword segment that decode it.
    pass_ends: Vec<u32>,
    /// Image-domain squared error left before the first pass and after each pass; empty unless the layers are chosen by distortion.
    remaining: Vec<f64>,
    /// Per pass: the shortest codeword segment that ends with it; empty unless the passes behind the chosen ones are dropped.
    cuts: Vec<SegmentEnd>,
}

/// How the blocks of a band are measured for the choice of their passes.
#[derive(Clone, Copy)]
struct Measure {
    /// Image-domain squared error per squared unit of the quantised coefficients.
    energy: f64,
    reversible: bool,
    /// The passes behind the chosen ones are dropped, so the segments must be cut exactly.
    drops_passes: bool,
}

struct BandBlocks {
    across: usize,
    down: usize,
    blocks: Vec<EncodedBlock>,
    /// Band rectangle in band coordinates and the code-block size exponents (blocks sit on the grid of the band).
    rect: Rect,
    cb: (usize, usize),
}

impl BandBlocks {
    /// The blocks that lie in `region` (band coordinates, a precinct's part of the band), moved out of `self`.
    fn take_region(&mut self, (x0, y0, x1, y1): Rect) -> Self {
        let (cw, ch) = self.cb;
        let mut part = Self {
            across: 0,
            down: 0,
            blocks: Vec::new(),
            rect: (x0, y0, x1, y1),
            cb: self.cb,
        };
        if x1 <= x0 || y1 <= y0 {
            return part;
        }
        let (grid_x, grid_y) = (self.rect.0 >> cw, self.rect.1 >> ch);
        let (bx0, bx1) = (x0 >> cw, x1.div_ceil(1 << cw));
        let (by0, by1) = (y0 >> ch, y1.div_ceil(1 << ch));
        part.across = bx1 - bx0;
        part.down = by1 - by0;
        for by in by0..by1 {
            for bx in bx0..bx1 {
                let at = (by - grid_y) * self.across + (bx - grid_x);
                part.blocks.push(core::mem::take(&mut self.blocks[at]));
            }
        }
        part
    }
}

/// Variants of the codestream the encoder can write.
#[derive(Clone, Copy, Default)]
pub(crate) struct Profile {
    /// High-throughput block coding (T.814, cleanup pass only) instead of the MQ coder.
    pub ht: bool,
    /// With `ht` and a quantisation step: the cleanup pass one bit plane higher plus significance propagation and
    /// magnitude refinement passes (isolated magnitudes of 1 are lost).
    pub ht_refine: bool,
    /// RPCL progression order (the packets of one precinct per resolution are the same as with LRCP).
    pub rpcl: bool,
    /// Code-block style bits of the COD marker for the MQ coder (`t1::STYLE_*`; ignored with `ht`).
    pub style: u8,
    /// Tile edge in samples (0: one tile). At most 32768 pixels of image.
    pub tile: u32,
    /// Quality layers (0 and 1: one), MQ coder only; the passes are spread over the layers by bit plane.
    pub layers: u32,
    /// Progression order 0 to 4 (LRCP, RLCP, RPCL, PCRL, CPRL); `rpcl` overrides it with 2.
    pub order: u8,
    /// Tile-parts per tile (0 and 1: one); the packets are divided evenly, at most 255.
    pub tile_parts: u32,
    /// Where a tile-part ends; `Even` uses `tile_parts`, the others start a new one whenever the resolution or the layer changes in progression order.
    pub tile_split: TilePartSplit,
    /// Spread the layers by rate-distortion slope instead of by bit plane (MQ coder, more than one layer).
    pub rd_layers: bool,
    /// Precinct size exponent (1 to 15, every resolution; the code blocks shrink to fit); 0: one precinct per resolution.
    pub precinct: u8,
    /// One tile and one layer: only the coding passes that lower the squared error most per byte, so many that the codestream has at most this many bytes (MQ coder without style bits).
    pub max_bytes: Option<u64>,
}

/// Coding a block costs far more than a thread start, so even a band of a few blocks is spread over the threads.
const MIN_PARALLEL_BLOCKS: usize = 4;

/// A tile (or a picture of tiles) with fewer samples is coded faster than threads start.
const MIN_PARALLEL_SAMPLES: usize = 1 << 14;

fn encode_band(
    plane: &dwt::Band<i32>,
    ht: bool,
    refine: bool,
    style: u8,
    orientation: Orientation,
    max_planes: u32,
    cb_w: usize,
    cb_h: usize,
    origin: (usize, usize),
    layered: bool,
    measure: Option<Measure>,
    threads: usize,
) -> Result<BandBlocks> {
    let ((ox, oy), (bw, bh)) = (origin, (1usize << cb_w, 1usize << cb_h));
    // blocks sit on the grid of the band coordinates, so the first and last ones of a tile band can be partial
    let span = |origin: usize, len: usize, exp: usize| {
        if len == 0 {
            0
        } else {
            ((origin + len - 1) >> exp) - (origin >> exp) + 1
        }
    };
    let (across, down) = (span(ox, plane.w, cb_w), span(oy, plane.h, cb_h));
    let positions: Vec<(usize, usize)> = (0..down).flat_map(|by| (0..across).map(move |bx| (bx, by))).collect();
    let block_threads = if positions.len() >= MIN_PARALLEL_BLOCKS {
        threads
    } else {
        1
    };
    let encoded = crate::threading::map_parallel(&positions, block_threads, |&(bx, by)| {
        let x0 = (((ox >> cb_w) + bx) * bw).max(ox) - ox;
        let y0 = (((oy >> cb_h) + by) * bh).max(oy) - oy;
        let w = ((((ox >> cb_w) + bx + 1) * bw).min(ox + plane.w) - ox) - x0;
        let h = ((((oy >> cb_h) + by + 1) * bh).min(oy + plane.h) - oy) - y0;
        let mut values = Vec::with_capacity(w * h);
        for y in 0..h {
            values.extend_from_slice(&plane.data[(y0 + y) * plane.w + x0..][..w]);
        }
        let refined = if refine && max_planes >= 2 {
            ht_enc::encode_block_refined(&values, w, h)
        } else {
            None
        };
        let (mut remaining, mut cuts) = (Vec::new(), Vec::new());
        let (segments, numbps, passes, pass_ends) = if let Some((cleanup, refinement)) = refined {
            let numbps = 32
                - values
                    .iter()
                    .map(|v| v.unsigned_abs())
                    .max()
                    .unwrap_or(0)
                    .leading_zeros();
            let ends = vec![cleanup.len() as u32, refinement.len() as u32, refinement.len() as u32];
            (vec![cleanup, refinement], numbps, 3, ends)
        } else if ht {
            let (data, numbps) = ht_enc::encode_block(&values, w, h);
            let ends = vec![data.len() as u32; usize::from(numbps > 0)];
            (vec![data], numbps, u32::from(numbps > 0), ends)
        } else if let (Some(measure), 0) = (measure, style) {
            let block = t1_fast::encode_block_measured(&values, w, h, orientation, measure.reversible);
            remaining = block.remaining.into_iter().map(|e| e * measure.energy).collect();
            let pass_ends = if measure.drops_passes {
                cuts = block.cuts;
                cuts.iter().map(|cut| cut.len()).collect()
            } else {
                block.pass_ends
            };
            (vec![block.data], block.numbps, block.passes, pass_ends)
        } else if style == 0 && !layered {
            let (data, numbps, passes) = t1::encode_block(&values, w, h, orientation, 0);
            let ends = vec![data.len() as u32; passes as usize];
            (vec![data], numbps, passes, ends)
        } else if let Some(measure) = measure {
            let (segments, numbps, passes, pass_ends, errors) =
                t1::encode_block_measured(&values, w, h, orientation, style, true);
            remaining = errors.into_iter().map(|e| e * measure.energy).collect();
            (segments, numbps, passes, pass_ends)
        } else {
            t1::encode_block_segments(&values, w, h, orientation, style)
        };
        if numbps > max_planes {
            return Err(Error::unsupported(
                "jpeg2000",
                "coefficients exceed the quantisation range",
            ));
        }
        // an HT cleanup pass sits at bit plane 0 whatever the block's magnitudes are (they are coded in the segment itself)
        let zero_planes = if ht && passes > 0 {
            max_planes - if passes == 3 { 2 } else { 1 }
        } else {
            max_planes - numbps
        };
        Ok(EncodedBlock {
            segments,
            passes,
            zero_planes,
            numbps,
            pass_ends,
            remaining,
            cuts,
        })
    });
    let blocks = encoded.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(BandBlocks {
        across,
        down,
        blocks,
        rect: (ox, oy, ox + plane.w, oy + plane.h),
        cb: (cb_w, cb_h),
    })
}

/// Cuts the bands of one resolution into the blocks of every precinct, in precinct raster order.
fn split_precincts(bands: &mut [BandBlocks], grid: &ResolutionGrid, resolution: usize) -> Vec<Vec<BandBlocks>> {
    let (band_x, band_y) = if resolution == 0 {
        (grid.ppx, grid.ppy)
    } else {
        (grid.ppx - 1, grid.ppy - 1)
    };
    let (grid_x, grid_y) = (grid.rect.0 >> grid.ppx, grid.rect.1 >> grid.ppy);
    let mut out = Vec::with_capacity(grid.across * grid.down);
    for py in 0..grid.down {
        for px in 0..grid.across {
            out.push(
                bands
                    .iter_mut()
                    .map(|band| {
                        let rect = band.rect;
                        band.take_region((
                            rect.0.max((grid_x + px) << band_x),
                            rect.1.max((grid_y + py) << band_y),
                            rect.2.min((grid_x + px + 1) << band_x),
                            rect.3.min((grid_y + py + 1) << band_y),
                        ))
                    })
                    .collect(),
            );
        }
    }
    out
}

fn forward_rct(planes: &mut [Vec<i32>]) {
    for i in 0..planes[0].len() {
        let (r, g, b) = (planes[0][i], planes[1][i], planes[2][i]);
        planes[0][i] = (r + 2 * g + b) >> 2;
        planes[1][i] = b - g;
        planes[2][i] = r - g;
    }
}

/// Forward irreversible colour transform (T.800 G.2) on level-shifted planes.
fn forward_ict(planes: &mut [Vec<f32>]) {
    for i in 0..planes[0].len() {
        let (r, g, b) = (planes[0][i], planes[1][i], planes[2][i]);
        planes[0][i] = 0.299 * r + 0.587 * g + 0.114 * b;
        planes[1][i] = -0.168_75 * r - 0.331_26 * g + 0.5 * b;
        planes[2][i] = 0.5 * r - 0.418_69 * g - 0.081_31 * b;
    }
}

/// Encodes unsigned planes of `precision` bits (1..=16) with `levels` decompositions and 2^`cb_exp` square blocks; reversible 5/3 when `step` is `None`, otherwise the irreversible 9/7 with dead-zone quantisation; an error of `step` in one coefficient of any band adds `step` squared to the squared error of the picture (in sample units).
pub(crate) fn encode(
    planes: &[Vec<u16>],
    w: usize,
    h: usize,
    precision: u8,
    levels: usize,
    cb_exp: usize,
    threads: usize,
) -> Result<Vec<u8>> {
    encode_with(
        planes,
        w,
        h,
        precision,
        levels,
        cb_exp,
        threads,
        None,
        Profile::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_with(
    planes: &[Vec<u16>],
    w: usize,
    h: usize,
    precision: u8,
    levels: usize,
    cb_exp: usize,
    threads: usize,
    step: Option<f32>,
    profile: Profile,
) -> Result<Vec<u8>> {
    let ht = profile.ht;
    let refine = ht && profile.ht_refine && step.is_some();
    let style = if ht { 0 } else { profile.style };
    let layers = profile.layers.max(1);
    let order = if profile.rpcl { 2 } else { profile.order };
    if order > 4 {
        return Err(Error::InvalidArgument("JPEG 2000 progression order above 4".into()));
    }
    let ht_layers = ht && refine && layers == 2;
    if layers > 1 && ((ht && !ht_layers) || style & t1::STYLE_BYPASS != 0 || layers > 255) {
        return Err(Error::unsupported(
            "jpeg2000",
            "several layers with HTJ2K or the bypass style, or more than 255",
        ));
    }
    if profile.max_bytes.is_some() && (ht || style != 0 || layers > 1 || profile.tile != 0) {
        return Err(Error::unsupported(
            "jpeg2000",
            "a target size with HTJ2K, code-block styles, layers or tiles",
        ));
    }
    if planes.is_empty() || planes.len() > 4 || w == 0 || h == 0 || levels > 32 || !(2..=6).contains(&cb_exp) {
        return Err(Error::InvalidArgument(
            "unsupported JPEG 2000 encoder parameters".into(),
        ));
    }
    let shift = 1i32 << (precision - 1);
    let mct = planes.len() >= 3;
    let gains: Vec<u32> = core::iter::once(0).chain((0..levels).flat_map(|_| [1, 1, 2])).collect();
    let steps: Vec<(u32, u32)> = match step {
        Some(step) => gains
            .iter()
            .enumerate()
            .map(|(band, &gain)| step_parameters(precision, gain, step / band_norm(band, levels) as f32))
            .collect(),
        None => gains.iter().map(|&g| (u32::from(precision) + g + 1, 0)).collect(),
    };
    let max_planes_of = |band: usize| max_planes(steps[band]);
    if profile.precinct > MAX_PRECINCT_EXPONENT {
        return Err(Error::InvalidArgument(
            "JPEG 2000 precinct size exponent above 15".into(),
        ));
    }
    let precinct_exponent = if profile.precinct == 0 {
        MAX_PRECINCT_EXPONENT
    } else {
        profile.precinct
    };
    let precinct_sizes = vec![(usize::from(precinct_exponent), usize::from(precinct_exponent)); levels + 1];

    let tile = profile.tile as usize;
    let (tw, th) = if tile == 0 { (w, h) } else { (tile, tile) };
    if tile != 0 && w.max(h) > 32768 {
        return Err(Error::InvalidArgument(
            "tiled JPEG 2000 images are at most 32768 pixels wide and high".into(),
        ));
    }
    let mut out = main_header(&Header {
        size: (w, h),
        tile: (tw, th),
        components: planes.len(),
        precision,
        ht,
        style,
        order,
        layers,
        colour_transform: mct,
        levels,
        cb_exp,
        precinct_sizes: (profile.precinct != 0).then_some(&precinct_sizes[..]),
        reversible: step.is_none(),
        steps: &steps,
    });
    let tile_budget = profile.max_bytes.map(|limit| rd::Budget {
        limit,
        overhead: (out.len() + TILE_PART_HEADER_BYTES + END_MARKER_BYTES) as u64,
    });

    let encode_tile =
        |planes: &[Vec<u16>], w: usize, h: usize, (ox, oy): (usize, usize), threads: usize| -> Result<Vec<Vec<u8>>> {
            let threads = if w * h * planes.len() < MIN_PARALLEL_SAMPLES {
                1
            } else {
                threads
            };
            let level_origin = |l: usize| ((ox + (1 << l) - 1) >> l, (oy + (1 << l) - 1) >> l);
            let parity_of = |l: usize| {
                let (x, y) = level_origin(l);
                (x & 1, y & 1)
            };
            let decomposed: Vec<(dwt::Band<i32>, Vec<[dwt::Band<i32>; 3]>)> = if step.is_none() {
                let mut work: Vec<Vec<i32>> = planes
                    .iter()
                    .map(|p| p.iter().map(|&v| i32::from(v) - shift).collect())
                    .collect();
                if mct {
                    forward_rct(&mut work);
                }
                let work: Vec<Mutex<Vec<i32>>> = work.into_iter().map(Mutex::new).collect();
                crate::threading::map_parallel(&work, threads, |cell| {
                    let mut guard = cell.lock();
                    let plane = &mut *guard;
                    {
                        let (mut cw, mut ch) = (w, h);
                        let mut details = Vec::new();
                        for level in 0..levels {
                            let parity = parity_of(level);
                            dwt::forward_53_2d(plane, cw, ch, parity);
                            let [ll, hl, lh, hh] = dwt::deinterleave(plane, cw, ch, parity);
                            details.push([hl, lh, hh]);
                            cw = ll.w;
                            ch = ll.h;
                            *plane = ll.data;
                        }
                        (
                            dwt::Band {
                                w: cw,
                                h: ch,
                                data: core::mem::take(plane),
                            },
                            details,
                        )
                    }
                })
            } else {
                let mut work: Vec<Vec<f32>> = planes
                    .iter()
                    .map(|p| p.iter().map(|&v| f32::from(v) - shift as f32).collect())
                    .collect();
                if mct {
                    forward_ict(&mut work);
                }
                let quantise = |band: dwt::Band<f32>, index: usize| {
                    let (e, m) = steps[index];
                    let gain = gains[index];
                    let delta = 2f32.powi(i32::from(precision) + gain as i32 - e as i32) * (1.0 + m as f32 / 2048.0);
                    dwt::Band {
                        w: band.w,
                        h: band.h,
                        data: band
                            .data
                            .iter()
                            .map(|&c| (c.abs() / delta).floor().copysign(c) as i32)
                            .collect(),
                    }
                };
                let work: Vec<Mutex<Vec<f32>>> = work.into_iter().map(Mutex::new).collect();
                crate::threading::map_parallel(&work, threads, |cell| {
                    let mut guard = cell.lock();
                    let plane = &mut *guard;
                    {
                        let (mut cw, mut ch) = (w, h);
                        let mut details = Vec::new();
                        for level in 0..levels {
                            let parity = parity_of(level);
                            dwt::forward_97_2d(plane, cw, ch, parity);
                            let [ll, hl, lh, hh] = dwt::deinterleave(plane, cw, ch, parity);
                            let first = 1 + 3 * (levels - 1 - level);
                            details.push([quantise(hl, first), quantise(lh, first + 1), quantise(hh, first + 2)]);
                            cw = ll.w;
                            ch = ll.h;
                            *plane = ll.data;
                        }
                        let ll = dwt::Band {
                            w: cw,
                            h: ch,
                            data: core::mem::take(plane),
                        };
                        (quantise(ll, 0), details)
                    }
                })
            };

            let band_origin = |level: usize, orientation: Orientation| {
                let (x, y) = level_origin(level);
                match orientation {
                    Orientation::Hl => (x >> 1, (y + 1) >> 1),
                    Orientation::Lh => ((x + 1) >> 1, y >> 1),
                    _ => (x >> 1, y >> 1),
                }
            };
            let tile_rect = (ox, oy, ox + w, oy + h);
            let grid = ComponentGrid::new(tile_rect, (1, 1), levels, &precinct_sizes);
            let block_exponents = |r: usize| {
                let (ppx, ppy) = precinct_sizes[r];
                let (band_x, band_y) = if r == 0 { (ppx, ppy) } else { (ppx - 1, ppy - 1) };
                (cb_exp.min(band_x), cb_exp.min(band_y))
            };
            let by_distortion = profile.max_bytes.is_some() || profile.rd_layers && layers > 1 && !ht;
            let measure_of = |component: usize, index: usize, level: usize, horizontal: bool, vertical: bool| {
                by_distortion.then(|| {
                    let delta = if step.is_some() {
                        let (e, m) = steps[index];
                        f64::from(
                            2f32.powi(i32::from(precision) + gains[index] as i32 - e as i32)
                                * (1.0 + m as f32 / 2048.0),
                        )
                    } else {
                        1.0
                    };
                    let reversible = step.is_none();
                    let colour = if mct {
                        rd::colour_energy(component, reversible)
                    } else {
                        1.0
                    };
                    Measure {
                        energy: rd::band_energy(level, horizontal, vertical, reversible) * colour * delta * delta,
                        reversible,
                        drops_passes: profile.max_bytes.is_some(),
                    }
                })
            };
            let mut component_packets: Vec<Vec<Vec<BandBlocks>>> = Vec::new();
            for (component, (ll, details)) in decomposed.iter().enumerate() {
                let max_planes = max_planes_of;
                let mut resolutions = Vec::with_capacity(levels + 1);
                resolutions.push(vec![encode_band(
                    ll,
                    ht,
                    refine,
                    style,
                    Orientation::Ll,
                    max_planes(0),
                    block_exponents(0).0,
                    block_exponents(0).1,
                    level_origin(levels),
                    layers > 1 && !ht,
                    measure_of(component, 0, levels, false, false),
                    threads,
                )?]);
                for (r, bands) in details.iter().rev().enumerate() {
                    let first = 1 + 3 * r;
                    let orientations = [Orientation::Hl, Orientation::Lh, Orientation::Hh];
                    let mut encoded = Vec::new();
                    for (k, band) in bands.iter().enumerate() {
                        encoded.push(encode_band(
                            band,
                            ht,
                            refine,
                            style,
                            orientations[k],
                            max_planes(first + k),
                            block_exponents(r + 1).0,
                            block_exponents(r + 1).1,
                            band_origin(levels - 1 - r, orientations[k]),
                            layers > 1 && !ht,
                            measure_of(component, first + k, levels - r, k != 1, k != 0),
                            threads,
                        )?);
                    }
                    resolutions.push(encoded);
                }
                component_packets.push(resolutions);
            }

            let precincts: Vec<Vec<Vec<Vec<BandBlocks>>>> = component_packets
                .into_iter()
                .map(|resolutions| {
                    resolutions
                        .into_iter()
                        .enumerate()
                        .map(|(r, mut bands)| split_precincts(&mut bands, &grid.resolutions[r], r))
                        .collect()
                })
                .collect();
            let top_plane = precincts
                .iter()
                .flatten()
                .flatten()
                .flatten()
                .flat_map(|band| band.blocks.iter().map(|b| b.numbps))
                .max()
                .unwrap_or(0);
            let cutoffs = if let Some(budget) = tile_budget {
                Some(rd::cutoff_for_size(&precincts, budget)?)
            } else if by_distortion {
                let hulls: Vec<Vec<rd::HullPoint>> = precincts
                    .iter()
                    .flatten()
                    .flatten()
                    .flatten()
                    .flat_map(|band| band.blocks.iter())
                    .map(|block| rd::hull(block, style))
                    .collect();
                Some(rd::Cutoffs {
                    slopes: rd::thresholds(&hulls, layers),
                    keeps_all: true,
                })
            } else {
                None
            };
            let mut states: Vec<Vec<Vec<Vec<BandState>>>> = precincts
                .iter()
                .map(|resolutions| {
                    resolutions
                        .iter()
                        .map(|precincts| {
                            precincts
                                .iter()
                                .map(|bands| {
                                    bands
                                        .iter()
                                        .map(|b| {
                                            BandState::new(
                                                b,
                                                layers,
                                                top_plane,
                                                if ht { t1::STYLE_HT } else { style },
                                                cutoffs.as_ref(),
                                            )
                                        })
                                        .collect()
                                })
                                .collect()
                        })
                        .collect()
                })
                .collect();
            let (layer_count, resolution_count, component_count) = (layers as usize, levels + 1, states.len());
            let grids = vec![grid; component_count];
            let sequence = volume_order(
                order,
                0..resolution_count,
                0..component_count,
                layer_count,
                tile_rect,
                &grids,
            );
            let boundary_key = |&(layer, r, _, _): &(usize, usize, usize, usize)| match profile.tile_split {
                TilePartSplit::Even => 0,
                TilePartSplit::Resolution => r,
                TilePartSplit::Layer => layer,
            };
            let cuts: Vec<usize> = if profile.tile_split == TilePartSplit::Even {
                let parts = (profile.tile_parts.clamp(1, 255) as usize).min(sequence.len().max(1));
                let per_part = sequence.len().div_ceil(parts).max(1);
                (per_part..sequence.len()).step_by(per_part).collect()
            } else {
                (1..sequence.len())
                    .filter(|&i| boundary_key(&sequence[i]) != boundary_key(&sequence[i - 1]))
                    .collect()
            };
            if cuts.len() >= MAX_TILE_PARTS {
                return Err(Error::InvalidArgument(
                    "this progression order and split need more than 255 tile-parts per tile".into(),
                ));
            }
            let packets: Vec<Vec<u8>> = sequence
                .into_iter()
                .map(|(layer, r, c, k)| packet(&mut states[c][r][k], layer, if ht { t1::STYLE_HT } else { style }))
                .collect();
            let mut parts = Vec::with_capacity(cuts.len() + 1);
            let mut start = 0;
            for end in cuts.into_iter().chain(core::iter::once(packets.len())) {
                parts.push(packets[start..end].concat());
                start = end;
            }
            Ok(parts)
        };

    let (tiles_x, tiles_y) = (w.div_ceil(tw), h.div_ceil(th));
    if tiles_x * tiles_y > 65535 {
        return Err(Error::InvalidArgument("more than 65535 JPEG 2000 tiles".into()));
    }
    let positions: Vec<(usize, usize)> = (0..tiles_y)
        .flat_map(|ty| (0..tiles_x).map(move |tx| (tx, ty)))
        .collect();
    let budget = if w * h * planes.len() < MIN_PARALLEL_SAMPLES {
        1
    } else {
        crate::threading::resolve(threads)
    };
    let (tile_threads, inner_threads) = crate::threading::split_budget(budget, positions.len());
    let tile_data = crate::threading::map_parallel(&positions, tile_threads, |&(tx, ty)| {
        let (x0, y0) = (tx * tw, ty * th);
        let (cw, ch) = (tw.min(w - x0), th.min(h - y0));
        let region: Vec<Vec<u16>> = if positions.len() == 1 {
            planes.to_vec()
        } else {
            planes
                .iter()
                .map(|plane| {
                    (y0..y0 + ch)
                        .flat_map(|y| plane[y * w + x0..y * w + x0 + cw].iter().copied())
                        .collect()
                })
                .collect()
        };
        encode_tile(&region, cw, ch, (x0, y0), inner_threads)
    })
    .into_iter()
    .collect::<Result<Vec<_>>>()?;

    for (index, parts) in tile_data.iter().enumerate() {
        for (part, data) in parts.iter().enumerate() {
            out.extend_from_slice(&[0xFF, 0x90, 0, 10]);
            out.extend_from_slice(&(index as u16).to_be_bytes());
            out.extend_from_slice(&((TILE_PART_HEADER_BYTES + data.len()) as u32).to_be_bytes());
            out.extend_from_slice(&[part as u8, parts.len() as u8, 0xFF, 0x93]);
            out.extend_from_slice(data);
        }
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorType, Image, Limits, Scale, codecs::DecodeOptions};

    fn picture(w: usize, h: usize, channels: usize, precision: u8, seed: u32) -> Vec<Vec<u16>> {
        let max = (1u32 << precision) - 1;
        (0..channels)
            .map(|c| {
                (0..w * h)
                    .map(|i| {
                        let (x, y) = ((i % w) as u32, (i / w) as u32);
                        let noise = (x.wrapping_mul(2654435761u32) ^ y.wrapping_mul(40503) ^ seed)
                            .wrapping_mul(2246822519)
                            >> 24;
                        ((x * 7 + y * 3 + c as u32 * 50 + noise % 17) % (max + 1)) as u16
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn own_encoder_and_decoder_round_trip() {
        let options = DecodeOptions {
            scale: Scale::Full,
            limits: Limits::default(),
            threads: 0,
            partial: false,
            ..Default::default()
        };
        for (w, h) in [(1usize, 1usize), (7, 5), (33, 17), (64, 64), (100, 37), (130, 70)] {
            for (channels, color) in [(1, ColorType::Gray), (3, ColorType::Rgb)] {
                for precision in [8u8, 12] {
                    for levels in [0usize, 1, 3, 5] {
                        let planes = picture(w, h, channels, precision, (w * h) as u32);
                        let stream = encode(&planes, w, h, precision, levels, 4, 1).unwrap();
                        let decoded = super::super::decoder::decode(&stream, &options).unwrap();
                        let expected = Image::from_planes(w as u32, h as u32, precision, color, &planes).unwrap();
                        assert_eq!(
                            decoded, expected,
                            "{w}x{h} {channels} channels {precision} bits {levels} levels"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn code_block_threads_do_not_change_the_stream() {
        let (w, h) = (700usize, 520usize);
        let planes = picture(w, h, 3, 8, 11);
        let single = encode(&planes, w, h, 8, 3, 5, 1).unwrap();
        assert_eq!(single, encode(&planes, w, h, 8, 3, 5, 4).unwrap());
    }
}
