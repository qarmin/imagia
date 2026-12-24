//! Modular sub-bitstreams with a one-leaf tree: the DC image and the HF metadata of `VarDCT` frames.

use super::{
    bits::BitSink,
    entropy::{Coder, pack_signed},
};
use crate::{
    codecs::jxl_dec::modular::predictor::{Predictor, Weighted, WpHeader, neighbours, predict},
    prelude::*,
};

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

/// Writes a complete stream with an explicit tree (in breadth first node order); `leaf_of(channel, x, y)` names the leaf (in node order) a sample falls into; its predictor and offset give the residual and its index the context. Without `all_zero` the leaves must be `Zero` or `Gradient`.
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
    write_tree(out, tree_nodes, Transform::None);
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
    let mut coder = Coder::build_ans(leaves, [&tokens[..]]);
    coder.write_header(out);
    coder.write_stream(out, if all_zero { &[] } else { &tokens });
}

/// The transform a stream declares (the caller has applied it to the samples).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transform {
    None,
    /// RCT of type 6 (`YCoCg`) over the first three channels.
    Rct,
    /// A palette of `nb_colours` entries over the first `num_c` channels, no deltas; the meta channel (`nb_colours` x `num_c`) comes first in the channel list.
    Palette {
        num_c: usize,
        nb_colours: usize,
    },
}

const BEGIN_CHANNEL_BITS: u32 = 3;
const NUM_C_SELECTORS: [usize; 3] = [1, 3, 4];
const NUM_C_BITS: u32 = 13;
const SHORT_COLOURS_BITS: u32 = 8;
const LONG_COLOURS_BITS: u32 = 10;
const LONG_COLOURS_OFFSET: usize = 256;
const D_PRED_BITS: u32 = 4;

fn write_palette_header(out: &mut BitSink, num_c: usize, nb_colours: usize) {
    out.put(2, 1);
    out.put(2, 0);
    out.put(BEGIN_CHANNEL_BITS, 0);
    if let Some(selector) = NUM_C_SELECTORS.iter().position(|&n| n == num_c) {
        out.put(2, selector as u64);
    } else {
        out.put(2, 3);
        out.put(NUM_C_BITS, (num_c - 1) as u64);
    }
    if nb_colours < LONG_COLOURS_OFFSET {
        out.put(2, 0);
        out.put(SHORT_COLOURS_BITS, nb_colours as u64);
    } else {
        out.put(2, 1);
        out.put(LONG_COLOURS_BITS, (nb_colours - LONG_COLOURS_OFFSET) as u64);
    }
    out.put(2, 0);
    out.put(D_PRED_BITS, 0);
}

/// Stream header (global tree not used, default weighted predictor parameters, the transform) and the tree.
fn write_tree(out: &mut BitSink, tree_nodes: &[Node], transform: Transform) {
    out.flag(false);
    out.flag(true);
    match transform {
        Transform::None => out.put(2, 0),
        Transform::Rct => {
            out.put(2, 1);
            out.put(2, 0);
            out.put(2, 0);
            out.put(3, 0);
            out.put(2, 0);
        }
        Transform::Palette { num_c, nb_colours } => {
            out.put(2, 1);
            write_palette_header(out, num_c, nb_colours);
        }
    }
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
                    Predictor::SelfCorrecting => 6,
                    _ => panic!("only Zero and Gradient are written"),
                };
                tree.extend([(1, 0), (2, id), (3, pack_signed(offset)), (4, 0), (5, 0)]);
            }
        }
    }
    let mut tree_coder = Coder::build(6, [&tree[..]]);
    tree_coder.write_header(out);
    for &(ctx, value) in &tree {
        tree_coder.put(out, ctx, value);
    }
}

/// A MA tree as a value; `above` is taken when `property > value`.
pub(crate) enum Tree {
    Leaf(Predictor, i32),
    Split {
        property: u32,
        value: i32,
        above: Box<Self>,
        below: Box<Self>,
    },
}

struct Flat {
    nodes: Vec<Node>,
    children: Vec<Option<(usize, usize)>>,
    leaf_index: Vec<usize>,
}

fn flatten(tree: &Tree) -> Flat {
    let mut queue: Vec<&Tree> = vec![tree];
    let mut flat = Flat {
        nodes: Vec::new(),
        children: Vec::new(),
        leaf_index: Vec::new(),
    };
    let mut leaves = 0;
    let mut at = 0;
    while at < queue.len() {
        match queue[at] {
            Tree::Leaf(predictor, offset) => {
                flat.nodes.push(Node::Leaf {
                    predictor: *predictor,
                    offset: *offset,
                });
                flat.children.push(None);
                flat.leaf_index.push(leaves);
                leaves += 1;
            }
            Tree::Split {
                property,
                value,
                above,
                below,
            } => {
                flat.nodes.push(Node::Decision {
                    property: *property,
                    value: *value,
                });
                flat.children.push(Some((queue.len(), queue.len() + 1)));
                flat.leaf_index.push(usize::MAX);
                queue.push(above);
                queue.push(below);
            }
        }
        at += 1;
    }
    flat
}

/// Property 15 (largest weighted predictor error) and the channel index are the only properties a `Tree` of this writer may test.
pub(crate) const PROPERTY_CHANNEL: u32 = 0;
pub(crate) const PROPERTY_MAX_ERROR: u32 = 15;

/// Complete stream of `channels` coded with `tree` and the default weighted predictor.
pub(crate) fn write_adaptive_stream(out: &mut BitSink, channels: &[Channel], tree: &Tree) {
    write_adaptive_stream_with(out, channels, tree, Transform::None);
}

/// Like `write_adaptive_stream`; `transform` is declared in the header (the caller has applied it).
pub(crate) fn write_adaptive_stream_with(out: &mut BitSink, channels: &[Channel], tree: &Tree, transform: Transform) {
    let flat = flatten(tree);
    write_tree(out, &flat.nodes, transform);
    let mut tokens: Vec<(u32, u32)> = Vec::new();
    for (index, c) in channels.iter().enumerate() {
        let mut weighted = Weighted::new(c.width, WpHeader::default_params());
        for y in 0..c.height {
            for x in 0..c.width {
                let nb = neighbours(c.data, c.width, x, y);
                let wp = weighted.predict_at(&nb);
                let mut node = 0;
                while let Some((above, below)) = flat.children[node] {
                    let Node::Decision { property, value } = flat.nodes[node] else {
                        unreachable!()
                    };
                    let seen = match property {
                        PROPERTY_CHANNEL => index as i32,
                        PROPERTY_MAX_ERROR => wp.max_error(),
                        _ => unreachable!("unsupported property"),
                    };
                    node = if seen > value { above } else { below };
                }
                let Node::Leaf { predictor, offset } = flat.nodes[node] else {
                    unreachable!()
                };
                let sample = c.data[y * c.width + x];
                let residual = sample
                    .wrapping_sub(predict(predictor, &nb, Some(&wp)))
                    .wrapping_sub(offset);
                tokens.push((flat.leaf_index[node] as u32, pack_signed(residual)));
                weighted.record(&wp, sample);
            }
        }
    }
    let leaves = flat.leaf_index.iter().filter(|&&l| l != usize::MAX).count();
    let mut coder = Coder::build_ans(leaves, [&tokens[..]]);
    coder.write_header(out);
    coder.write_stream(out, &tokens);
}

/// The header, tree and entropy code of a stream without samples (the global stream of a frame whose extra channels all live in group streams).
pub(crate) fn write_empty_stream(out: &mut BitSink, tree: &Tree) {
    write_empty_stream_with(out, tree, Transform::None);
}

pub(crate) fn write_empty_stream_with(out: &mut BitSink, tree: &Tree, transform: Transform) {
    let flat = flatten(tree);
    write_tree(out, &flat.nodes, transform);
    let leaves = flat.leaf_index.iter().filter(|&&l| l != usize::MAX).count();
    let mut coder = Coder::build_ans(leaves, [&[][..]]);
    coder.write_header(out);
    coder.write_stream(out, &[]);
}
