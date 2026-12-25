//! Packet assembly: per-band coding state over the layers and the packet header and body of one layer.

use super::{
    BandBlocks, EncodedBlock,
    bits::{BitWriter, TagTreeEncoder},
    rd, t1,
};
use crate::prelude::*;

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
pub(super) struct BandState<'a> {
    across: usize,
    blocks: &'a [EncodedBlock],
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

impl<'a> BandState<'a> {
    pub(super) fn new(
        band: &'a BandBlocks,
        layers: u32,
        top_plane: u32,
        style: u8,
        cutoffs: Option<&rd::Cutoffs>,
    ) -> Self {
        let step = ((i64::from(top_plane) + i64::from(layers) - 1) / i64::from(layers)).max(1);
        let cumulative: Vec<Vec<u32>> = band
            .blocks
            .iter()
            .map(|block| {
                if let Some(cutoffs) = cutoffs {
                    return rd::cumulative(block, style, cutoffs);
                }
                if style & t1::STYLE_HT != 0 && layers == 2 {
                    // the cleanup pass in the first layer, the refinement passes (one segment) in the second
                    return vec![block.passes.min(1), block.passes];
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
            blocks: &band.blocks,
            cumulative,
        }
    }
}

pub(super) fn packet(bands: &mut [BandState], layer: usize, style: u8) -> Vec<u8> {
    let (mut out, body) = packet_parts(bands, layer, style);
    for piece in body {
        out.extend_from_slice(piece);
    }
    out
}

/// The header of a packet and the pieces of its body.
pub(super) fn packet_parts<'a>(bands: &mut [BandState<'a>], layer: usize, style: u8) -> (Vec<u8>, Vec<&'a [u8]>) {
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
            let mut chunks: Vec<(u32, u32)> = Vec::new();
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
                chunks.push((take, (end - start) as u32));
                if let Some(cut) = block.cuts.get((pass + take - 1) as usize) {
                    body.extend(cut.pieces(&block.segments[segment]));
                } else {
                    body.push(&block.segments[segment][start..end]);
                }
                pass += take;
            }
            let needed = chunks
                .iter()
                .map(|&(take, len)| (32 - len.leading_zeros()).saturating_sub(take.ilog2()))
                .fold(band.lblock[index], u32::max);
            for _ in band.lblock[index]..needed {
                bits.bit(true);
            }
            bits.bit(false);
            band.lblock[index] = needed;
            for &(take, len) in &chunks {
                bits.bits(len, needed + 31 - take.leading_zeros());
            }
        }
    }
    (bits.finish(), body)
}
