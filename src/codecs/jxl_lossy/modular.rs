//! Modular sub-bitstreams with a one-leaf tree: the DC image and the HF metadata of `VarDCT` frames.

use super::{
    bits::BitSink,
    entropy::{Coder, pack_signed},
};
use crate::codecs::jxl_dec::modular::predictor::{Predictor, neighbours, predict};

/// A node of the one-sided MA tree in breadth first order (children of decision `i` follow all earlier nodes' children).
#[derive(Clone, Copy)]
pub(crate) enum Node {
    /// Goes to the first child when `property > value`.
    Decision {
        property: u32,
        value: i32,
    },
    Leaf {
        predictor: Predictor,
        offset: i32,
    },
}

pub(crate) struct Channel<'a> {
    pub width: usize,
    pub height: usize,
    pub data: &'a [i32],
}

/// Writes a complete stream: header, a tree with one leaf (`predictor`), the code and the residuals of all channels in order.
/// `all_zero` promises that every residual is 0 (then nothing but the code is written).
pub(crate) fn write_stream(out: &mut BitSink, channels: &[Channel], predictor: Predictor, all_zero: bool) {
    write_tree_stream(
        out,
        channels,
        &[Node::Leaf { predictor, offset: 0 }],
        predictor,
        all_zero,
    );
}

/// Like `write_stream` with an explicit tree; with `all_zero` every leaf must predict the data exactly. `predictor` is the one residuals are taken against when not `all_zero` (a tree with a single leaf).
pub(crate) fn write_tree_stream(
    out: &mut BitSink,
    channels: &[Channel],
    tree_nodes: &[Node],
    predictor: Predictor,
    all_zero: bool,
) {
    write_leaf_stream(out, channels, tree_nodes, predictor, all_zero, &|_, _, _| 0);
}

/// Like `write_tree_stream` where `leaf_of(channel, x, y)` names the leaf (in node order) a sample falls into; its predictor and offset give the residual and its index the context. Without `all_zero` the leaves must be `Zero` or `Gradient`.
pub(crate) fn write_leaf_stream(
    out: &mut BitSink,
    channels: &[Channel],
    tree_nodes: &[Node],
    predictor: Predictor,
    all_zero: bool,
    leaf_of: &dyn Fn(usize, usize, usize) -> usize,
) {
    let leaf_nodes: Vec<(Predictor, i32)> = tree_nodes
        .iter()
        .filter_map(|n| match *n {
            Node::Leaf { predictor, offset } => Some((predictor, offset)),
            Node::Decision { .. } => None,
        })
        .collect();
    out.flag(false);
    out.flag(true);
    out.put(2, 0);
    let mut tree: Vec<(u32, u32)> = Vec::new();
    for node in tree_nodes {
        match *node {
            Node::Decision { property, value } => {
                tree.push((1, property + 1));
                tree.push((0, pack_signed(value)));
            }
            Node::Leaf { predictor, offset } => {
                let id = match predictor {
                    Predictor::Zero => 0,
                    Predictor::Gradient => 5,
                    _ => panic!("only Zero and Gradient are written"),
                };
                tree.extend([(1, 0), (2, id), (3, pack_signed(offset)), (4, 0), (5, 0)]);
            }
        }
    }
    let tree_coder = Coder::build(6, [&tree[..]]);
    tree_coder.write_header(out);
    for &(ctx, value) in &tree {
        tree_coder.put(out, ctx, value);
    }
    let tokens: Vec<(u32, u32)> = if all_zero {
        vec![(0, 0)]
    } else {
        let mut tokens = Vec::new();
        for (index, c) in channels.iter().enumerate() {
            for y in 0..c.height {
                for x in 0..c.width {
                    let nb = neighbours(c.data, c.width, x, y);
                    let leaf = leaf_of(index, x, y);
                    let (leaf_predictor, offset) = if leaf_nodes.len() > 1 {
                        leaf_nodes[leaf]
                    } else {
                        (predictor, 0)
                    };
                    let residual = c.data[y * c.width + x]
                        .wrapping_sub(predict(leaf_predictor, &nb, None))
                        .wrapping_sub(offset);
                    tokens.push((leaf as u32, pack_signed(residual)));
                }
            }
        }
        tokens
    };
    let leaves = tree_nodes.iter().filter(|n| matches!(n, Node::Leaf { .. })).count();
    let coder = Coder::build(leaves, [&tokens[..]]);
    coder.write_header(out);
    if !all_zero {
        for &(ctx, value) in &tokens {
            coder.put(out, ctx, value);
        }
    }
}
