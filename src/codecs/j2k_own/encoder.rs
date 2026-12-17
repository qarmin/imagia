//! JPEG 2000 encoder (5/3 or 9/7 wavelet, MQ or HT block coder, tiles, layers, progression orders, precincts). Shares the
//! geometry conventions of `tile.rs` (precinct size 2^15 unless asked, blocks aligned to the origin).

use super::{
    dwt, ht_enc,
    t1::{self, Orientation},
    tile::{ComponentGrid, Rect, ResolutionGrid, volume_order},
};
use crate::{Error, Result, TilePartSplit};

mod rd;

const GUARD_BITS: u32 = 3;
const MAX_PRECINCT_EXPONENT: u8 = 15;
const MAX_TILE_PARTS: usize = 255;

struct BitWriter {
    out: Vec<u8>,
    current: u8,
    free: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            current: 0,
            free: 8,
        }
    }

    fn bit(&mut self, bit: bool) {
        self.free -= 1;
        self.current |= u8::from(bit) << self.free;
        if self.free == 0 {
            self.flush();
        }
    }

    fn bits(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            self.bit((value >> shift) & 1 == 1);
        }
    }

    fn flush(&mut self) {
        self.out.push(self.current);
        self.free = if self.current == 0xFF { 7 } else { 8 };
        self.current = 0;
    }

    fn finish(mut self) -> Vec<u8> {
        let capacity = if self.out.last() == Some(&0xFF) { 7 } else { 8 };
        if self.free != capacity {
            self.flush();
        }
        if self.out.last() == Some(&0xFF) {
            self.out.push(0);
        }
        self.out
    }
}

struct EncNode {
    parent: Option<usize>,
    value: u32,
    low: u32,
    known: bool,
}

/// Encoder side of the tag tree of `tagtree.rs`.
struct TagTreeEncoder {
    nodes: Vec<EncNode>,
    width: usize,
}

impl TagTreeEncoder {
    fn new(width: usize, height: usize, values: &[u32]) -> Self {
        let mut nodes: Vec<EncNode> = values
            .iter()
            .map(|&value| EncNode {
                parent: None,
                value,
                low: 0,
                known: false,
            })
            .collect();
        let (mut w, mut h, mut first) = (width, height, 0);
        while w * h > 1 {
            let (pw, ph) = (w.div_ceil(2), h.div_ceil(2));
            let next = nodes.len();
            for _ in 0..pw * ph {
                nodes.push(EncNode {
                    parent: None,
                    value: u32::MAX,
                    low: 0,
                    known: false,
                });
            }
            for y in 0..h {
                for x in 0..w {
                    let child = first + y * w + x;
                    let parent = next + (y / 2) * pw + x / 2;
                    nodes[child].parent = Some(parent);
                    nodes[parent].value = nodes[parent].value.min(nodes[child].value);
                }
            }
            first = next;
            w = pw;
            h = ph;
        }
        Self {
            nodes,
            width: width.max(1),
        }
    }

    fn encode(&mut self, bits: &mut BitWriter, x: usize, y: usize, threshold: u32) {
        let mut path = vec![y * self.width + x];
        while let Some(parent) = self.nodes[*path.last().unwrap_or(&0)].parent {
            path.push(parent);
        }
        let mut low = 0;
        for &node in path.iter().rev() {
            let n = &mut self.nodes[node];
            if n.low < low {
                n.low = low;
            }
            while n.low < threshold {
                if n.low >= n.value {
                    if !n.known {
                        bits.bit(true);
                        n.known = true;
                    }
                    break;
                }
                bits.bit(false);
                n.low += 1;
            }
            low = n.low;
        }
    }
}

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
                part.blocks.push(std::mem::take(&mut self.blocks[at]));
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
}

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
    measured_energy: Option<f64>,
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
    let block_threads = if plane.w * plane.h * 4 >= crate::threading::MIN_PARALLEL_BYTES {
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
        let mut remaining = Vec::new();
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
        } else if style == 0 && !layered {
            let (data, numbps, passes) = t1::encode_block(&values, w, h, orientation, 0);
            let ends = vec![data.len() as u32; passes as usize];
            (vec![data], numbps, passes, ends)
        } else if let Some(energy) = measured_energy {
            let (segments, numbps, passes, pass_ends, errors) =
                t1::encode_block_measured(&values, w, h, orientation, style, true);
            remaining = errors.into_iter().map(|e| e * energy).collect();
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

fn write_passes(bits: &mut BitWriter, passes: u32) {
    match passes {
        1 => bits.bit(false),
        2 => bits.bits(0b10, 2),
        3..=5 => {
            bits.bits(0b11, 2);
            bits.bits(passes - 3, 2);
        }
        6..=36 => {
            bits.bits(0b1111, 4);
            bits.bits(passes - 6, 5);
        }
        _ => {
            bits.bits(0x1FF, 9);
            bits.bits(passes - 37, 7);
        }
    }
}

/// The packet coding state of one band over the layers: tag trees, Lblock values, which blocks were included before.
struct BandState {
    across: usize,
    blocks: Vec<EncodedBlock>,
    /// Cumulative number of passes after each layer, per block.
    cumulative: Vec<Vec<u32>>,
    inclusion: TagTreeEncoder,
    zero_planes: TagTreeEncoder,
    lblock: Vec<u32>,
    included: Vec<bool>,
}

/// Passes of a block with `numbps` planes whose plane is at or above `cutoff` (pass 0 is the cleanup of the top plane).
fn passes_down_to(numbps: u32, passes: u32, cutoff: i64) -> u32 {
    (0..passes)
        .take_while(|&pass| i64::from(numbps) - 1 - i64::from(pass.div_ceil(3)) >= cutoff)
        .count() as u32
}

impl BandState {
    fn new(band: BandBlocks, layers: u32, top_plane: u32, style: u8, cutoffs: Option<&[f64]>) -> Self {
        let step = ((i64::from(top_plane) + i64::from(layers) - 1) / i64::from(layers)).max(1);
        let cumulative: Vec<Vec<u32>> = band
            .blocks
            .iter()
            .map(|block| {
                if let Some(cutoffs) = cutoffs {
                    return rd::cumulative(block, style, cutoffs);
                }
                (0..layers)
                    .map(|layer| {
                        if layer + 1 == layers {
                            block.passes
                        } else {
                            let cutoff = i64::from(top_plane) - 1 - (i64::from(layer) + 1) * step;
                            passes_down_to(block.numbps, block.passes, cutoff)
                        }
                    })
                    .collect()
            })
            .collect();
        let first_layer: Vec<u32> = cumulative
            .iter()
            .map(|c| c.iter().position(|&n| n > 0).map_or(layers, |l| l as u32))
            .collect();
        let zero: Vec<u32> = band.blocks.iter().map(|b| b.zero_planes).collect();
        Self {
            across: band.across,
            inclusion: TagTreeEncoder::new(band.across, band.down, &first_layer),
            zero_planes: TagTreeEncoder::new(band.across, band.down, &zero),
            lblock: vec![3; band.blocks.len()],
            included: vec![false; band.blocks.len()],
            blocks: band.blocks,
            cumulative,
        }
    }
}

fn packet(bands: &mut [BandState], layer: usize, style: u8) -> Vec<u8> {
    let mut bits = BitWriter::new();
    bits.bit(true);
    let mut body = Vec::new();
    for band in bands {
        for index in 0..band.blocks.len() {
            let (x, y) = (index % band.across, index / band.across);
            let before = if layer == 0 {
                0
            } else {
                band.cumulative[index][layer - 1]
            };
            let after = band.cumulative[index][layer];
            let now = after > before;
            if band.included[index] {
                bits.bit(now);
            } else {
                band.inclusion.encode(&mut bits, x, y, layer as u32 + 1);
                if now {
                    band.included[index] = true;
                    for threshold in 1..=band.blocks[index].zero_planes + 1 {
                        band.zero_planes.encode(&mut bits, x, y, threshold);
                    }
                }
            }
            if !now {
                continue;
            }
            let block = &band.blocks[index];
            write_passes(&mut bits, after - before);
            let mut chunks: Vec<(u32, u32, &[u8])> = Vec::new();
            let mut pass = before;
            while pass < after {
                let (segment, room) = t1::segment_of(pass, style);
                let take = room.min(after - pass);
                let end = block.pass_ends[(pass + take - 1) as usize] as usize;
                let start = if pass > 0 && t1::segment_of(pass - 1, style).0 == segment {
                    block.pass_ends[(pass - 1) as usize] as usize
                } else {
                    0
                };
                chunks.push((take, (end - start) as u32, &block.segments[segment][start..end]));
                pass += take;
            }
            let needed = chunks
                .iter()
                .map(|&(take, len, _)| (32 - len.leading_zeros()).saturating_sub(31 - take.leading_zeros()))
                .fold(band.lblock[index], u32::max);
            for _ in band.lblock[index]..needed {
                bits.bit(true);
            }
            bits.bit(false);
            band.lblock[index] = needed;
            for &(take, len, data) in &chunks {
                bits.bits(len, needed + 31 - take.leading_zeros());
                body.extend_from_slice(data);
            }
        }
    }
    let mut out = bits.finish();
    out.extend_from_slice(&body);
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

fn marker(out: &mut Vec<u8>, code: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, code]);
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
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

/// QCD exponent and mantissa that give the quantisation step `step` for a band of the given gain (inverse of the decoder's formula).
fn step_parameters(precision: u8, gain: u32, step: f32) -> (u32, u32) {
    let floor = step.log2().floor();
    let exponent = (i32::from(precision) + gain as i32 - floor as i32).clamp(0, 31);
    let mantissa = (((step / 2f32.powf(floor)) - 1.0) * 2048.0).round().clamp(0.0, 2047.0);
    (exponent as u32, mantissa as u32)
}

/// Encodes unsigned planes of `precision` bits (1..=16) with `levels` decompositions and 2^`cb_exp` square blocks; reversible 5/3 when `step` is `None`, otherwise the irreversible 9/7 with dead-zone quantisation by `step` (in sample units).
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
    if layers > 1 && (ht || style & t1::STYLE_BYPASS != 0 || layers > 255) {
        return Err(Error::unsupported(
            "jpeg2000",
            "several layers with HTJ2K or the bypass style, or more than 255",
        ));
    }
    if planes.is_empty() || planes.len() > 4 || w == 0 || h == 0 || levels > 32 || !(2..=6).contains(&cb_exp) {
        return Err(Error::InvalidArgument(
            "unsupported JPEG 2000 encoder parameters".into(),
        ));
    }
    let shift = 1i32 << (precision - 1);
    let mct = planes.len() >= 3;
    let gains: Vec<u32> = std::iter::once(0).chain((0..levels).flat_map(|_| [1, 1, 2])).collect();
    let steps: Vec<(u32, u32)> = match step {
        Some(step) => gains.iter().map(|&g| step_parameters(precision, g, step)).collect(),
        None => gains.iter().map(|&g| (u32::from(precision) + g + 1, 0)).collect(),
    };
    let band_exponents: Vec<u32> = steps.iter().map(|s| s.0).collect();
    let max_planes_of = |band: usize| GUARD_BITS + band_exponents[band] - 1;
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

    let encode_tile = |planes: &[Vec<u16>], w: usize, h: usize, (ox, oy): (usize, usize)| -> Result<Vec<Vec<u8>>> {
        let level_origin = |l: usize| ((ox + (1 << l) - 1) >> l, (oy + (1 << l) - 1) >> l);
        let parity_of = |l: usize| {
            let (x, y) = level_origin(l);
            (x & 1, y & 1)
        };
        let decomposed: Vec<(dwt::Band<i32>, Vec<[dwt::Band<i32>; 3]>)> = match step {
            None => {
                let mut work: Vec<Vec<i32>> = planes
                    .iter()
                    .map(|p| p.iter().map(|&v| i32::from(v) - shift).collect())
                    .collect();
                if mct {
                    forward_rct(&mut work);
                }
                work.iter_mut()
                    .map(|plane| {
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
                                data: std::mem::take(plane),
                            },
                            details,
                        )
                    })
                    .collect()
            }
            Some(_) => {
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
                work.iter_mut()
                    .map(|plane| {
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
                            data: std::mem::take(plane),
                        };
                        (quantise(ll, 0), details)
                    })
                    .collect()
            }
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
        let measure = profile.rd_layers && layers > 1 && !ht;
        let energy_of = |index: usize, level: usize, horizontal: bool, vertical: bool| {
            measure.then(|| {
                let delta = if step.is_some() {
                    let (e, m) = steps[index];
                    f64::from(
                        2f32.powi(i32::from(precision) + gains[index] as i32 - e as i32) * (1.0 + m as f32 / 2048.0),
                    )
                } else {
                    1.0
                };
                rd::band_energy(level, horizontal, vertical, step.is_none()) * delta * delta
            })
        };
        let mut component_packets: Vec<Vec<Vec<BandBlocks>>> = Vec::new();
        for (ll, details) in &decomposed {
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
                layers > 1,
                energy_of(0, levels, false, false),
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
                        layers > 1,
                        energy_of(first + k, levels - r, k != 1, k != 0),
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
        let cutoffs = measure.then(|| {
            let hulls: Vec<Vec<rd::HullPoint>> = precincts
                .iter()
                .flatten()
                .flatten()
                .flatten()
                .flat_map(|band| band.blocks.iter())
                .map(|block| rd::hull(block, style))
                .collect();
            rd::thresholds(&hulls, layers)
        });
        let mut states: Vec<Vec<Vec<Vec<BandState>>>> = precincts
            .into_iter()
            .map(|resolutions| {
                resolutions
                    .into_iter()
                    .map(|precincts| {
                        precincts
                            .into_iter()
                            .map(|bands| {
                                bands
                                    .into_iter()
                                    .map(|b| BandState::new(b, layers, top_plane, style, cutoffs.as_deref()))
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
        for end in cuts.into_iter().chain(std::iter::once(packets.len())) {
            parts.push(packets[start..end].concat());
            start = end;
        }
        Ok(parts)
    };

    let tile = profile.tile as usize;
    let (tw, th) = if tile == 0 { (w, h) } else { (tile, tile) };
    if tile != 0 && w.max(h) > 32768 {
        return Err(Error::InvalidArgument(
            "tiled JPEG 2000 images are at most 32768 pixels wide and high".into(),
        ));
    }
    let (tiles_x, tiles_y) = (w.div_ceil(tw), h.div_ceil(th));
    if tiles_x * tiles_y > 65535 {
        return Err(Error::InvalidArgument("more than 65535 JPEG 2000 tiles".into()));
    }
    let mut tile_data = Vec::with_capacity(tiles_x * tiles_y);
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let (x0, y0) = (tx * tw, ty * th);
            let (cw, ch) = (tw.min(w - x0), th.min(h - y0));
            let region: Vec<Vec<u16>> = if tiles_x * tiles_y == 1 {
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
            tile_data.push(encode_tile(&region, cw, ch, (x0, y0))?);
        }
    }

    let mut out = vec![0xFF, 0x4F];
    let mut siz = if ht { vec![0x40, 0] } else { vec![0, 0] };
    for v in [w, h, 0, 0, tw, th, 0, 0] {
        siz.extend_from_slice(&(v as u32).to_be_bytes());
    }
    siz.extend_from_slice(&(planes.len() as u16).to_be_bytes());
    for _ in planes {
        siz.extend_from_slice(&[precision - 1, 1, 1]);
    }
    marker(&mut out, 0x51, &siz);
    if ht {
        let magb = (0..steps.len()).map(max_planes_of).max().unwrap_or(0);
        let low = match magb {
            0..=8 => 0,
            9..=27 => magb - 8,
            _ => 13 + (magb >> 2),
        };
        let ccap = low as u16 | if step.is_some() { 0x20 } else { 0 };
        let mut cap = 0x0002_0000_u32.to_be_bytes().to_vec();
        cap.extend_from_slice(&ccap.to_be_bytes());
        marker(&mut out, 0x50, &cap);
    }
    let mut cod = vec![
        u8::from(profile.precinct != 0),
        order,
        0,
        layers as u8,
        u8::from(mct),
        levels as u8,
        cb_exp as u8 - 2,
        cb_exp as u8 - 2,
        if ht { 0x40 } else { style },
        u8::from(step.is_none()),
    ];
    if profile.precinct != 0 {
        cod.extend(precinct_sizes.iter().map(|&(x, y)| x as u8 | (y as u8) << 4));
    }
    marker(&mut out, 0x52, &cod);
    let mut qcd = vec![((GUARD_BITS as u8) << 5) | if step.is_some() { 2 } else { 0 }];
    if step.is_some() {
        for &(e, m) in &steps {
            qcd.extend_from_slice(&(((e as u16) << 11) | m as u16).to_be_bytes());
        }
    } else {
        qcd.extend(band_exponents.iter().map(|&e| (e as u8) << 3));
    }
    marker(&mut out, 0x5C, &qcd);
    for (index, parts) in tile_data.iter().enumerate() {
        for (part, data) in parts.iter().enumerate() {
            out.extend_from_slice(&[0xFF, 0x90, 0, 10]);
            out.extend_from_slice(&(index as u16).to_be_bytes());
            out.extend_from_slice(&((12 + 2 + data.len()) as u32).to_be_bytes());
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
