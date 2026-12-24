//! Per pass HF configuration: coefficient orders (natural or permuted) and the entropy decoder of the HF coefficients.

use super::lf::HfBlockContext;
use crate::{
    Error, Result,
    codecs::jxl_dec::{
        bitreader::{BitReader, U32Dist},
        entropy::{Decoder, read_permutation},
    },
    prelude::*,
    sync::OnceLock,
};

const CODEC: &str = "jxl";

/// Block size in coefficients (width, height) of each order class, indexed by `TransformType::order_id`.
pub(crate) const BLOCK_SIZES: [(usize, usize); 13] = [
    (8, 8),
    (8, 8),
    (16, 16),
    (32, 32),
    (16, 8),
    (32, 8),
    (32, 16),
    (64, 64),
    (64, 32),
    (128, 128),
    (128, 64),
    (256, 256),
    (256, 128),
];

/// Coefficient positions as (x, y) in zig-zag-like diagonal order, LLF coefficients first.
pub(crate) fn natural_order(order_id: usize) -> &'static [(u16, u16)] {
    static ORDERS: [OnceLock<Vec<(u16, u16)>>; 13] = [const { OnceLock::new() }; 13];
    ORDERS[order_id].get_or_init(|| compute_natural_order(BLOCK_SIZES[order_id]))
}

fn compute_natural_order((bw, bh): (usize, usize)) -> Vec<(u16, u16)> {
    let y_scale = bw / bh;
    let lbw = bw / 8;
    let lbh = bh / 8;
    let mut out = Vec::with_capacity(bw * bh);
    for idx in 0..lbw * lbh {
        out.push(((idx % lbw) as u16, (idx / lbw) as u16));
    }
    for dist in 1..2 * bw {
        let margin = dist.saturating_sub(bw);
        for order in margin..dist - margin {
            let (x, y) = if dist % 2 == 1 {
                (order, dist - 1 - order)
            } else {
                (dist - 1 - order, order)
            };
            if x < lbw && y < lbw {
                continue;
            }
            if y % y_scale != 0 {
                continue;
            }
            out.push((x as u16, (y / y_scale) as u16));
        }
    }
    out
}

pub(crate) struct HfPass {
    /// `[order_id][channel]`, empty when the natural order is used.
    permutation: Vec<[Vec<(u16, u16)>; 3]>,
    hf_dist: Decoder,
}

impl HfPass {
    pub(crate) fn parse(r: &mut BitReader, ctx: &HfBlockContext, num_hf_presets: u32) -> Result<Self> {
        let mut used_orders = r.read_u32([
            U32Dist::Val(0x5F),
            U32Dist::Val(0x13),
            U32Dist::Val(0),
            U32Dist::Bits(13),
        ])?;
        let mut order_decoder = if used_orders != 0 {
            Some(Decoder::parse(r, 8)?)
        } else {
            None
        };

        let mut permutation: Vec<[Vec<(u16, u16)>; 3]> =
            (0..13).map(|_| [Vec::new(), Vec::new(), Vec::new()]).collect();
        if let Some(decoder) = &mut order_decoder {
            for (idx, perms) in permutation.iter_mut().enumerate() {
                if used_orders & 1 != 0 {
                    let (bw, bh) = BLOCK_SIZES[idx];
                    let size = (bw * bh) as u32;
                    let skip = size / 64;
                    let natural = natural_order(idx);
                    for perm_out in perms.iter_mut() {
                        let perm = read_permutation(r, decoder, size, skip)?;
                        for &i in &perm {
                            perm_out.push(
                                *natural
                                    .get(i)
                                    .ok_or_else(|| Error::corrupt(CODEC, "order permutation index"))?,
                            );
                        }
                    }
                }
                used_orders >>= 1;
            }
            decoder.finalize(r)?;
        }

        let num_dist = 495usize
            .checked_mul(num_hf_presets as usize)
            .and_then(|v| v.checked_mul(ctx.num_block_clusters))
            .ok_or_else(|| Error::corrupt(CODEC, "HF distribution count"))?;
        let hf_dist = Decoder::parse(r, num_dist)?;
        Ok(Self { permutation, hf_dist })
    }

    /// A fresh copy of the entropy decoder; every pass group starts its own stream.
    pub(crate) fn clone_decoder(&self) -> Decoder {
        self.hf_dist.clone()
    }

    pub(crate) fn order(&self, order_id: usize, channel: usize) -> &[(u16, u16)] {
        let permuted = &self.permutation[order_id][channel];
        if permuted.is_empty() {
            natural_order(order_id)
        } else {
            permuted
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_is_a_permutation_of_all_positions() {
        for (id, &(bw, bh)) in BLOCK_SIZES.iter().enumerate() {
            let order = natural_order(id);
            assert_eq!(order.len(), bw * bh, "order {id}");
            let mut seen = vec![false; bw * bh];
            for &(x, y) in order {
                let (x, y) = (x as usize, y as usize);
                assert!(x < bw && y < bh, "order {id} position out of range");
                assert!(!seen[y * bw + x], "order {id} repeats a position");
                seen[y * bw + x] = true;
            }
        }
    }

    #[test]
    fn dct8_order_starts_like_the_zigzag() {
        let order = natural_order(0);
        assert_eq!(&order[..4], &[(0, 0), (1, 0), (0, 1), (0, 2)]);
    }
}
