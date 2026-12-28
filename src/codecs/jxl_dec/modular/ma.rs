//! Meta-adaptive (MA) context tree of the modular mode.

use alloc::{collections::VecDeque, sync::Arc};

use super::predictor::Predictor;
use crate::{
    Error, Result,
    codecs::jxl_dec::{
        bitreader::{BitReader, unpack_signed},
        entropy::Decoder,
    },
    prelude::*,
};

const CODEC: &str = "jxl";
const MAX_DEPTH: usize = 2048;

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Leaf {
    pub cluster: u8,
    pub predictor: Predictor,
    pub offset: i32,
    pub multiplier: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Node {
    /// Taken to `left` when the property is greater than `value`, else to `right`.
    Decision {
        property: u32,
        value: i32,
        left: u32,
        right: u32,
    },
    Leaf(Leaf),
}

#[derive(Debug)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    /// The leaf reached by looking properties up with `get`.
    pub(crate) fn leaf(&self, mut get: impl FnMut(u32) -> i32) -> &Leaf {
        let mut at = 0usize;
        loop {
            match &self.nodes[at] {
                Node::Decision {
                    property,
                    value,
                    left,
                    right,
                } => {
                    at = (if get(*property) > *value { *left } else { *right }) as usize;
                }
                Node::Leaf(leaf) => return leaf,
            }
        }
    }

    pub(crate) fn single_leaf(&self) -> Option<&Leaf> {
        match self.nodes.first() {
            Some(Node::Leaf(leaf)) => Some(leaf),
            _ => None,
        }
    }

    /// Whether weighted predictor state has to be kept: property 15 or predictor 6 is used.
    pub(crate) fn needs_weighted_predictor(&self) -> bool {
        self.nodes.iter().any(|n| match n {
            Node::Decision { property, .. } => *property == 15,
            Node::Leaf(l) => l.predictor == Predictor::SelfCorrecting,
        })
    }

    /// Number of previous channels the properties of the tree look at.
    pub(crate) fn prev_channels_used(&self) -> usize {
        let mut used = 0usize;
        for n in &self.nodes {
            if let Node::Decision { property, .. } = n
                && let Some(p) = property.checked_sub(16)
            {
                used = used.max(p as usize / 4 + 1);
            }
        }
        used
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MaConfig {
    tree: Arc<Tree>,
    decoder: Decoder,
}

impl MaConfig {
    pub(crate) fn decoder(&self) -> &Decoder {
        &self.decoder
    }

    /// Copy of the tree with the decisions on the channel index (0), the stream index (1) and on previous channels that do not exist resolved.
    pub(crate) fn specialize(&self, channel: u32, stream: u32, prev_channels: u32) -> Tree {
        let nodes = &self.tree.nodes;
        let resolve = |mut at: usize| -> usize {
            loop {
                let Node::Decision {
                    property,
                    value,
                    left,
                    right,
                } = nodes[at]
                else {
                    return at;
                };
                let go_left = match property {
                    0 => channel as i64 > i64::from(value),
                    1 => stream as i64 > i64::from(value),
                    p if p >= 16 && (p - 16) / 4 >= prev_channels => value < 0,
                    _ => return at,
                };
                at = (if go_left { left } else { right }) as usize;
            }
        };
        let mut out = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(resolve(0));
        while let Some(old) = queue.pop_front() {
            match nodes[old] {
                Node::Leaf(leaf) => out.push(Node::Leaf(leaf)),
                Node::Decision {
                    property,
                    value,
                    left,
                    right,
                } => {
                    let base = (out.len() + 1 + queue.len()) as u32;
                    out.push(Node::Decision {
                        property,
                        value,
                        left: base,
                        right: base + 1,
                    });
                    queue.push_back(resolve(left as usize));
                    queue.push_back(resolve(right as usize));
                }
            }
        }
        Tree { nodes: out }
    }

    /// Reads the tree and the distributions of its leaves; `node_limit` bounds the tree size.
    pub(crate) fn parse(r: &mut BitReader, node_limit: usize) -> Result<Self> {
        let mut tree_decoder = Decoder::parse(r, 6)?;
        let marker_cluster = tree_decoder.cluster_map()[1];
        if tree_decoder.single_token(marker_cluster).is_some_and(|t| t != 0) {
            return Err(bad("infinite MA tree"));
        }
        tree_decoder.begin(r)?;
        let mut nodes: Vec<Node> = Vec::new();
        let mut leaf_contexts: Vec<(usize, Predictor, i32, u32)> = Vec::new();
        let mut pending = 1usize;
        while pending > 0 {
            if nodes.len() > node_limit || nodes.len() >= 1 << 26 {
                return Err(bad("MA tree is too large"));
            }
            pending -= 1;
            let property = tree_decoder.read(r, 1, 0)?;
            if property > 0 {
                let value = unpack_signed(tree_decoder.read(r, 0, 0)?);
                nodes.push(Node::Decision {
                    property: property - 1,
                    value,
                    left: 0,
                    right: 0,
                });
                pending += 2;
            } else {
                let predictor = Predictor::from_u32(tree_decoder.read(r, 2, 0)?)?;
                let offset = unpack_signed(tree_decoder.read(r, 3, 0)?);
                let mul_log = tree_decoder.read(r, 4, 0)?;
                if mul_log > 30 {
                    return Err(bad("MA multiplier"));
                }
                let mul_bits = tree_decoder.read(r, 5, 0)?;
                if mul_bits > (1u32 << (31 - mul_log)) - 2 {
                    return Err(bad("MA multiplier"));
                }
                let multiplier = (mul_bits + 1) << mul_log;
                leaf_contexts.push((nodes.len(), predictor, offset, multiplier));
                nodes.push(Node::Leaf(Leaf {
                    cluster: 0,
                    predictor,
                    offset,
                    multiplier,
                }));
            }
            if r.overrun() {
                return Err(bad("truncated MA tree").with_kind(crate::ErrorKind::Truncated));
            }
        }
        tree_decoder.finalize(r)?;
        let decoder = Decoder::parse(r, leaf_contexts.len())?;
        let clusters = decoder.cluster_map();
        for (ctx, &(at, predictor, offset, multiplier)) in leaf_contexts.iter().enumerate() {
            nodes[at] = Node::Leaf(Leaf {
                cluster: clusters[ctx],
                predictor,
                offset,
                multiplier,
            });
        }
        let mut next = 1u32;
        let mut depth = vec![0usize; nodes.len()];
        for i in 0..nodes.len() {
            if let Node::Decision { left, right, .. } = &mut nodes[i] {
                *left = next;
                *right = next + 1;
                next += 2;
                let d = depth[i] + 1;
                if d > MAX_DEPTH {
                    return Err(bad("MA tree is too deep"));
                }
                depth[*left as usize] = d;
                depth[*right as usize] = d;
            }
        }
        Ok(Self {
            tree: Arc::new(Tree { nodes }),
            decoder,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(cluster: u8) -> Node {
        Node::Leaf(Leaf {
            cluster,
            predictor: Predictor::Zero,
            offset: 0,
            multiplier: 1,
        })
    }

    fn config(nodes: Vec<Node>) -> MaConfig {
        let mut bits = BitReader::new(&[0, 0, 0, 0]);
        let decoder = Decoder::parse(&mut bits, 1).unwrap_or_else(|_| panic!("a trivial decoder is needed"));
        MaConfig {
            tree: Arc::new(Tree { nodes }),
            decoder,
        }
    }

    #[test]
    fn evaluation_follows_greater_than_to_the_left() {
        let tree = Tree {
            nodes: vec![
                Node::Decision {
                    property: 3,
                    value: 5,
                    left: 1,
                    right: 2,
                },
                leaf(1),
                leaf(2),
            ],
        };
        assert_eq!(tree.leaf(|_| 6).cluster, 1);
        assert_eq!(tree.leaf(|_| 5).cluster, 2);
        assert_eq!(tree.leaf(|_| -9).cluster, 2);
    }

    #[test]
    fn specialising_resolves_channel_and_missing_previous_channel_decisions() {
        // root: channel > 0 ? (prop 16 > 0 ? leaf 1 : leaf 2) : leaf 3
        let nodes = vec![
            Node::Decision {
                property: 0,
                value: 0,
                left: 1,
                right: 2,
            },
            Node::Decision {
                property: 16,
                value: 0,
                left: 3,
                right: 4,
            },
            leaf(3),
            leaf(1),
            leaf(2),
        ];
        let cfg = config(nodes);
        let t = cfg.specialize(0, 0, 0);
        assert_eq!(t.single_leaf().map(|l| l.cluster), Some(3));
        let t = cfg.specialize(1, 0, 0);
        assert_eq!(t.single_leaf().map(|l| l.cluster), Some(2));
        let t = cfg.specialize(1, 0, 1);
        assert!(t.single_leaf().is_none());
        assert_eq!(t.leaf(|p| if p == 16 { 7 } else { 0 }).cluster, 1);
        assert_eq!(t.prev_channels_used(), 1);
    }
}
