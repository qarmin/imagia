//! Modular sub-bitstreams with the MA tree they are coded with: the DC image and the HF metadata of `VarDCT` frames, and lossless pictures.

use super::{
    bits::BitSink,
    entropy::{Coder, add_histograms, count_tokens, pack_signed},
    walk::{PROPERTY_CHANNEL, PROPERTY_MAX_ERROR, Walk},
};
use crate::{
    codecs::jxl_dec::modular::predictor::{Predictor, neighbours, predict},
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
    /// The colours of a palette, which later channels do not see as a previous channel.
    pub meta: bool,
}

impl<'a> Channel<'a> {
    pub(crate) fn new(width: usize, height: usize, data: &'a [i32]) -> Self {
        Self {
            width,
            height,
            data,
            meta: false,
        }
    }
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
    write_stream_header(out, false, Transform::None);
    write_tree(out, tree_nodes);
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

/// Stream header with the default weighted predictor parameters.
fn write_stream_header(out: &mut BitSink, use_global_tree: bool, transform: Transform) {
    out.flag(use_global_tree);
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
}

fn write_tree(out: &mut BitSink, tree_nodes: &[Node]) {
    let mut tree: Vec<(u32, u32)> = Vec::new();
    for node in tree_nodes {
        match *node {
            Node::Decision { property, value } => {
                tree.push((1, property + 1));
                tree.push((0, pack_signed(value)));
            }
            Node::Leaf { predictor, offset } => {
                tree.extend([(1, 0), (2, predictor as u32), (3, pack_signed(offset)), (4, 0), (5, 0)]);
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

impl Flat {
    fn leaves(&self) -> usize {
        self.leaf_index.iter().filter(|&&l| l != usize::MAX).count()
    }

    fn needs_weighted(&self) -> bool {
        self.nodes.iter().any(|node| {
            matches!(
                node,
                Node::Decision {
                    property: PROPERTY_MAX_ERROR,
                    ..
                } | Node::Leaf {
                    predictor: Predictor::SelfCorrecting,
                    ..
                }
            )
        })
    }

    /// The tree as the samples of `channel` see it, first node first.
    fn steps_for(&self, channel: usize) -> Vec<Step> {
        let mut steps = Vec::new();
        self.add_steps(0, channel as i32, &mut steps);
        steps
    }

    fn add_steps(&self, mut at: usize, channel: i32, steps: &mut Vec<Step>) {
        loop {
            match (self.nodes[at], self.children[at]) {
                (Node::Decision { property, value }, Some((above, below))) => {
                    if property == PROPERTY_CHANNEL {
                        at = if channel > value { above } else { below };
                        continue;
                    }
                    let here = steps.len();
                    steps.push(Step::Decision {
                        property,
                        value,
                        above: 0,
                        below: 0,
                    });
                    self.add_steps(above, channel, steps);
                    let second = steps.len();
                    self.add_steps(below, channel, steps);
                    steps[here] = Step::Decision {
                        property,
                        value,
                        above: here as u32 + 1,
                        below: second as u32,
                    };
                }
                (Node::Leaf { predictor, offset }, _) => steps.push(Step::Leaf {
                    context: self.leaf_index[at] as u32,
                    predictor,
                    offset,
                }),
                (Node::Decision { .. }, None) => unreachable!("a decision has children"),
            }
            return;
        }
    }

    /// (leaf, residual) of every sample of the stream.
    fn tokens(&self, channels: &[Channel]) -> Vec<(u32, u32)> {
        let weighted = self.needs_weighted();
        let mut tokens = Vec::with_capacity(channels.iter().map(|c| c.data.len()).sum());
        for index in 0..channels.len() {
            let steps = self.steps_for(index);
            Walk::new(channels, index, weighted).run(|sample| {
                let mut at = 0;
                loop {
                    match steps[at as usize] {
                        Step::Decision {
                            property,
                            value,
                            above,
                            below,
                        } => {
                            at = if sample.property(property) > value {
                                above
                            } else {
                                below
                            }
                        }
                        Step::Leaf {
                            context,
                            predictor,
                            offset,
                        } => {
                            let residual = sample
                                .value
                                .wrapping_sub(predict(predictor, &sample.around, sample.weighted.as_ref()))
                                .wrapping_sub(offset);
                            tokens.push((context, pack_signed(residual)));
                            break;
                        }
                    }
                }
            });
        }
        tokens
    }
}

#[derive(Clone, Copy)]
enum Step {
    Decision {
        property: u32,
        value: i32,
        above: u32,
        below: u32,
    },
    Leaf {
        context: u32,
        predictor: Predictor,
        offset: i32,
    },
}

/// A tree with the code of its leaves that several streams of a frame use.
pub(crate) struct SharedCode {
    flat: Flat,
    coder: Coder,
}

/// The tokens of one stream under a [`SharedTree`]: counts per leaf and, if kept, the tokens themselves as residual and leaf in one word.
pub(crate) struct StreamTokens {
    counts: Vec<Vec<u64>>,
    packed: Option<Vec<u32>>,
}

/// Room for the residuals of 16-bit samples after a colour transform, with their signs.
const RESIDUAL_BITS: u32 = 24;
const _: () = assert!(super::learn::MAX_LEAVES <= 1 << (u32::BITS - RESIDUAL_BITS));

/// A tree on the way to a [`SharedCode`]: the streams are counted first, in any order.
pub(crate) struct SharedTree(Flat);

impl SharedTree {
    pub(crate) fn new(tree: &Tree) -> Self {
        Self(flatten(tree))
    }

    pub(crate) fn tokens(&self, channels: &[Channel], keep: bool) -> StreamTokens {
        let tokens = self.0.tokens(channels);
        let mut counts = vec![Vec::new(); self.0.leaves()];
        count_tokens(&mut counts, &tokens);
        let packed = keep.then(|| {
            tokens
                .iter()
                .map(|&(leaf, residual)| leaf << RESIDUAL_BITS | residual)
                .collect()
        });
        StreamTokens { counts, packed }
    }

    pub(crate) fn finish(self, streams: &[StreamTokens]) -> SharedCode {
        let mut counts = vec![Vec::new(); self.0.leaves()];
        for stream in streams {
            add_histograms(&mut counts, &stream.counts);
        }
        SharedCode {
            coder: Coder::from_histograms(&counts, true),
            flat: self.0,
        }
    }
}

impl SharedCode {
    pub(crate) fn write(&mut self, out: &mut BitSink) {
        write_tree(out, &self.flat.nodes);
        self.coder.write_header(out);
    }

    /// A stream coded with this tree; [`Self::write`] comes first.
    pub(crate) fn write_stream(&self, out: &mut BitSink, channels: &[Channel], transform: Transform) {
        write_stream_header(out, true, transform);
        self.coder.write_stream(out, &self.flat.tokens(channels));
    }

    /// Like [`Self::write_stream`] with what [`SharedTree::tokens`] kept of the stream.
    pub(crate) fn write_kept(&self, out: &mut BitSink, tokens: &StreamTokens) -> bool {
        let Some(packed) = &tokens.packed else {
            return false;
        };
        write_stream_header(out, true, Transform::None);
        let tokens: Vec<(u32, u32)> = packed
            .iter()
            .map(|&t| (t >> RESIDUAL_BITS, t & ((1 << RESIDUAL_BITS) - 1)))
            .collect();
        self.coder.write_stream(out, &tokens);
        true
    }
}

/// Complete stream of `channels` coded with `tree` and the default weighted predictor.
pub(crate) fn write_adaptive_stream(out: &mut BitSink, channels: &[Channel], tree: &Tree) {
    write_adaptive_stream_with(out, channels, tree, Transform::None);
}

/// Like `write_adaptive_stream`; `transform` is declared in the header (the caller has applied it).
pub(crate) fn write_adaptive_stream_with(out: &mut BitSink, channels: &[Channel], tree: &Tree, transform: Transform) {
    let flat = flatten(tree);
    write_stream_header(out, false, transform);
    write_tree(out, &flat.nodes);
    let tokens = flat.tokens(channels);
    let mut coder = Coder::build_ans(flat.leaves(), [&tokens[..]]);
    coder.write_header(out);
    coder.write_stream(out, &tokens);
}

/// The header, tree and entropy code of a stream without samples (the global stream of a frame whose extra channels all live in group streams).
pub(crate) fn write_empty_stream(out: &mut BitSink, tree: &Tree) {
    write_empty_stream_with(out, tree, Transform::None);
}

pub(crate) fn write_empty_stream_with(out: &mut BitSink, tree: &Tree, transform: Transform) {
    let flat = flatten(tree);
    write_stream_header(out, false, transform);
    write_tree(out, &flat.nodes);
    let mut coder = Coder::build_ans(flat.leaves(), [&[][..]]);
    coder.write_header(out);
    coder.write_stream(out, &[]);
}
