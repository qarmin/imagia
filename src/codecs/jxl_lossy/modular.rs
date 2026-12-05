//! Modular sub-bitstreams with a one-leaf tree: the DC image and the HF metadata of VarDCT frames.

use super::bits::BitSink;
use super::entropy::{Coder, pack_signed};
use crate::codecs::jxl_dec::modular::predictor::{Predictor, neighbours, predict};

pub(crate) struct Channel<'a> {
    pub width: usize,
    pub height: usize,
    pub data: &'a [i32],
}

/// Writes a complete stream: header, a tree with one leaf (`predictor`), the code and the residuals of all channels in order.
/// `all_zero` promises that every residual is 0 (then nothing but the code is written).
pub(crate) fn write_stream(out: &mut BitSink, channels: &[Channel], predictor: Predictor, all_zero: bool) {
    out.flag(false);
    out.flag(true);
    out.put(2, 0);
    let predictor_id = match predictor {
        Predictor::Zero => 0,
        Predictor::Gradient => 5,
        _ => unreachable!("only Zero and Gradient are written"),
    };
    let tree = [(1, 0), (2, predictor_id), (3, 0), (4, 0), (5, 0)];
    let tree_coder = Coder::build(6, [&tree[..]]);
    tree_coder.write_header(out);
    for &(ctx, value) in &tree {
        tree_coder.put(out, ctx, value);
    }
    let tokens: Vec<(u32, u32)> = if all_zero {
        vec![(0, 0)]
    } else {
        let mut tokens = Vec::new();
        for c in channels {
            for y in 0..c.height {
                for x in 0..c.width {
                    let nb = neighbours(c.data, c.width, x, y);
                    let residual = c.data[y * c.width + x].wrapping_sub(predict(predictor, &nb, None));
                    tokens.push((0, pack_signed(residual)));
                }
            }
        }
        tokens
    };
    let coder = Coder::build(1, [&tokens[..]]);
    coder.write_header(out);
    if !all_zero {
        for &(ctx, value) in &tokens {
            coder.put(out, ctx, value);
        }
    }
}
