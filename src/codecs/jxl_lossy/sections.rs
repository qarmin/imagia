//! Sections of the lossy frame: headers, LF global (with the alpha stream), LF groups with the block metadata.

use super::{
    B_QM_SCALE, Coefficients, EPF_ITERATIONS, EPF_SHARPNESS, GROUP_PIXELS, LF_GROUP_BLOCKS, X_QM_SCALE, bits::BitSink,
    entropy, modular, patches::PATCH_SLOT,
};
use crate::{
    codecs::{
        jxl_dec::modular::predictor::Predictor,
        jxl_sequence::{CROP_DIST, FramePlace},
    },
    prelude::*,
};

/// Steps of the X, Y and B samples of a modular frame: those of the format times a power of two.
#[derive(Clone, Copy)]
pub(super) struct XybSteps {
    log2_scale: i32,
}

impl XybSteps {
    /// The steps of the format for X, Y and B as powers of two, before the division by 128.
    const LOG2_DEFAULTS: [i32; 3] = [-5, -2, -1];

    /// Scale of the steps up to each distance; one step more makes text look worse than the rest of the picture.
    const LARGEST_DISTANCES: [(f32, i32); 4] = [(0.2, -1), (0.7, 0), (1.4, 1), (5.0, 2)];

    pub(super) fn for_distance(distance: f32) -> Self {
        let finer = Self::LARGEST_DISTANCES.iter().find(|(largest, _)| distance <= *largest);
        Self {
            log2_scale: finer.map_or(3, |&(_, log2_scale)| log2_scale),
        }
    }

    pub(super) fn values(self) -> [f32; 3] {
        Self::LOG2_DEFAULTS.map(|log2| 2f32.powi(log2 - 7 + self.log2_scale))
    }

    pub(super) fn write(self, out: &mut BitSink) {
        const F16_EXPONENT_BIAS: i32 = 15;
        const F16_MANTISSA_BITS: u32 = 10;
        out.flag(self.log2_scale == 0);
        if self.log2_scale != 0 {
            for log2 in Self::LOG2_DEFAULTS {
                let exponent = (log2 + self.log2_scale + F16_EXPONENT_BIAS) as u64;
                out.put(16, exponent << F16_MANTISSA_BITS);
            }
        }
    }
}

pub(super) fn lf_global(
    global_scale: u32,
    dc_quant: u32,
    alpha: Option<&AlphaPlane>,
    patches: Option<&BitSink>,
) -> BitSink {
    let mut out = BitSink::new();
    if let Some(patches) = patches {
        out.append_bits(patches);
    }
    out.flag(true);
    out.u32_dist(global_scale, [(11, 1), (11, 2049), (12, 4097), (16, 8193)]);
    out.u32_dist(dc_quant, [(0, 16), (5, 1), (8, 1), (16, 1)]);
    out.flag(false);
    out.put(4, 0);
    out.put(4, 0);
    out.put(4, 0);
    out.put(4, 0);
    let map: Vec<u8> = (0..39).map(|i| (i / 13) as u8).collect();
    entropy::write_cluster_map(&mut out, &map, 3);
    out.flag(true);
    out.flag(false);
    if let Some(alpha) = alpha {
        if alpha.width <= GROUP_PIXELS && alpha.height <= GROUP_PIXELS {
            alpha.write_rect(&mut out, 0, 0, alpha.width, alpha.height);
        } else {
            modular::write_empty_stream(&mut out, &alpha_tree());
        }
    }
    out
}

pub(super) struct AlphaPlane {
    pub(super) width: usize,
    pub(super) height: usize,
    data: Vec<i32>,
}

impl AlphaPlane {
    pub(super) fn new(plane: &[u16], width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: plane.iter().map(|&v| i32::from(v)).collect(),
        }
    }

    pub(super) fn write_rect(&self, out: &mut BitSink, x0: usize, y0: usize, w: usize, h: usize) {
        let data: Vec<i32> = (0..h)
            .flat_map(|y| {
                self.data[(y0 + y) * self.width + x0..(y0 + y) * self.width + x0 + w]
                    .iter()
                    .copied()
            })
            .collect();
        let channel = modular::Channel::new(w, h, &data);
        let tree = match data.split_first() {
            Some((&first, rest)) if rest.iter().all(|&v| v == first) => modular::Tree::Leaf(Predictor::Zero, first),
            _ => alpha_tree(),
        };
        modular::write_adaptive_stream(out, &[channel], &tree);
    }
}

const DC_ERROR_SPLITS: [i32; 5] = [2, 6, 16, 40, 100];

/// Weighted predictor with the leaf chosen by the size of its recent errors.
fn by_error() -> modular::Tree {
    use modular::Tree;

    use super::walk::PROPERTY_MAX_ERROR;
    let mut tree = Tree::Leaf(Predictor::SelfCorrecting, 0);
    for &split in &DC_ERROR_SPLITS {
        tree = Tree::Split {
            property: PROPERTY_MAX_ERROR,
            value: split,
            above: Box::new(Tree::Leaf(Predictor::SelfCorrecting, 0)),
            below: Box::new(tree),
        };
    }
    tree
}

fn alpha_tree() -> modular::Tree {
    by_error()
}

fn dc_tree() -> modular::Tree {
    use modular::Tree;

    use super::walk::PROPERTY_CHANNEL;
    let by_error = by_error;
    let split_channel = |value: i32, above: Tree, below: Tree| Tree::Split {
        property: PROPERTY_CHANNEL,
        value,
        above: Box::new(above),
        below: Box::new(below),
    };
    split_channel(1, by_error(), split_channel(0, by_error(), by_error()))
}

pub(super) fn lf_group(
    coeffs: &Coefficients,
    blocks: (usize, usize),
    block_mul: u32,
    index: usize,
    per_row: usize,
) -> BitSink {
    let (bw, bh) = blocks;
    let (x0, y0) = ((index % per_row) * LF_GROUP_BLOCKS, (index / per_row) * LF_GROUP_BLOCKS);
    let (w, h) = (LF_GROUP_BLOCKS.min(bw - x0), LF_GROUP_BLOCKS.min(bh - y0));
    let mut planes: [Vec<i32>; 3] = core::array::from_fn(|_| Vec::with_capacity(w * h));
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                planes[c].push(coeffs.dc[c][(y0 + y) * bw + x0 + x]);
            }
        }
    }
    let mut out = BitSink::new();
    out.put(2, 0);
    let channel = |data| modular::Channel::new(w, h, data);
    modular::write_adaptive_stream(
        &mut out,
        &[
            channel(&planes[1][..]),
            channel(&planes[0][..]),
            channel(&planes[2][..]),
        ],
        &dc_tree(),
    );
    let mut kinds = Vec::new();
    let mut multipliers = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let block = &coeffs.blocks[coeffs.owner[(y0 + y) * bw + x0 + x]];
            if (block.x, block.y) == (x0 + x, y0 + y) {
                kinds.push(block.kind.type_id());
                multipliers.push(block_mul as i32 - 1);
            }
        }
    }
    let nb_blocks = kinds.len();
    let nb_bits = (w * h).next_power_of_two().trailing_zeros();
    out.put(nb_bits, (nb_blocks - 1) as u64);
    let zeros = vec![0i32; (w * h * 2).max((w.div_ceil(8)) * (h.div_ceil(8)))];
    let cfl = (w * 8).div_ceil(64) * (h * 8).div_ceil(64);
    let cfl_size = ((w * 8).div_ceil(64), (h * 8).div_ceil(64));
    let block_info: Vec<i32> = kinds.into_iter().chain(multipliers).collect();
    let sharpness = vec![EPF_SHARPNESS; w * h];
    let meta = [
        modular::Channel::new(cfl_size.0, cfl_size.1, &zeros[..cfl]),
        modular::Channel::new(cfl_size.0, cfl_size.1, &zeros[..cfl]),
        modular::Channel::new(nb_blocks, 2, &block_info),
        modular::Channel::new(w, h, &sharpness),
    ];
    let leaf = |offset| modular::Node::Leaf {
        predictor: Predictor::Zero,
        offset,
    };
    let tree = [
        modular::Node::Decision { property: 0, value: 1 },
        modular::Node::Decision { property: 0, value: 2 },
        leaf(0),
        leaf(EPF_SHARPNESS),
        modular::Node::Decision { property: 2, value: 0 },
        modular::Node::Leaf {
            predictor: Predictor::Gradient,
            offset: 0,
        },
        leaf(0),
    ];
    let leaf_of = |channel: usize, _x: usize, y: usize| match (channel, y) {
        (0 | 1, _) => 0,
        (3, _) => 1,
        (_, 0) => 3,
        _ => 2,
    };
    modular::write_leaf_stream(&mut out, &meta, &tree, Predictor::Zero, false, &leaf_of);
    out
}

/// What the image header says about the file.
pub(crate) struct ImageHead {
    pub width: usize,
    pub height: usize,
    pub bits: u8,
    pub gray: bool,
    pub alpha: bool,
    pub xyb: bool,
    /// Repeat count of an animation with ticks of a millisecond (0 = forever); `None` for a still image.
    pub loops: Option<u32>,
}

const LOOPS_DIST: [(u32, u32); 4] = [(0, 0), (3, 0), (16, 0), (32, 0)];

pub(crate) fn image_header(head: &ImageHead) -> Vec<u8> {
    let &ImageHead {
        width,
        height,
        bits,
        gray,
        alpha,
        xyb,
        loops,
    } = head;
    let mut out = BitSink::new();
    out.put(16, 0x0AFF);
    out.flag(false);
    let size = [(9, 1), (13, 1), (18, 1), (30, 1)];
    out.u32_dist(height as u32, size);
    out.put(3, 0);
    out.u32_dist(width as u32, size);
    out.flag(false);
    out.flag(loops.is_some());
    if let Some(loops) = loops {
        out.put(3, 0); // orientation
        out.flag(false); // no intrinsic size
        out.flag(false); // no preview
        out.flag(true); // animation
        out.put(2, 1); // 1000 ticks
        out.put(2, 0); // per second
        out.u32_dist(loops, LOOPS_DIST);
        out.flag(false); // no timecodes
    }
    out.flag(false);
    if bits == 8 {
        out.put(2, 0);
    } else {
        out.put(2, 0b11);
        out.put(6, u64::from(bits - 1));
    }
    out.flag(bits <= 14);
    if alpha {
        out.put(2, 1);
        if bits == 8 {
            out.flag(true);
        } else {
            out.flag(false);
            out.put(2, 0);
            out.flag(false);
            out.put(2, 0b11);
            out.put(6, u64::from(bits - 1));
            out.put(2, 0);
            out.put(2, 0);
            out.flag(false);
        }
    } else {
        out.put(2, 0);
    }
    out.flag(xyb);
    if gray {
        out.flag(false);
        out.flag(false);
        out.put(2, 1);
        out.put(2, 1);
        out.flag(false);
        out.put(2, 2);
        out.put(4, 13 - 2);
        out.put(2, 1);
    } else {
        out.flag(true);
    }
    if loops.is_some() {
        out.flag(true); // default tone mapping
    }
    out.put(2, 0);
    out.flag(true);
    out.finish()
}

pub(super) fn frame_header(sections: &[usize], alpha: bool, patches: bool, place: FramePlace) -> BitSink {
    let mut out = BitSink::new();
    out.flag(false);
    out.put(2, REGULAR_FRAME);
    out.flag(false);
    out.u64_value(if patches { FLAG_PATCHES } else { 0 });
    out.put(2, 0);
    if alpha {
        out.put(2, 0);
    }
    out.put(3, u64::from(X_QM_SCALE));
    out.put(3, u64::from(B_QM_SCALE));
    out.put(2, 0);
    place.write(alpha, &mut out);
    out.put(2, 0);
    out.flag(false);
    out.flag(true);
    out.flag(false);
    out.put(2, EPF_ITERATIONS);
    if EPF_ITERATIONS > 0 {
        for _ in 0..3 {
            out.flag(false);
        }
    }
    out.put(2, 0);
    out.put(2, 0);
    out.flag(false);
    out.pad_to_byte();
    for &size in sections {
        out.u32_dist(size as u32, [(10, 0), (14, 1024), (22, 17408), (30, 4_211_712)]);
    }
    out.pad_to_byte();
    out
}

/// What a modular frame is for.
#[derive(Clone, Copy)]
pub(super) enum FrameRole<'a> {
    Shown {
        place: FramePlace,
        /// The patch dictionary.
        patches: Option<&'a BitSink>,
    },
    /// A hidden frame with the patches of the next one.
    Patches {
        width: usize,
        height: usize,
        /// The steps of the samples in a picture with XYB colours.
        xyb: Option<XybSteps>,
    },
}

const REGULAR_FRAME: u64 = 0;
const REFERENCE_FRAME: u64 = 2;
const FLAG_PATCHES: u64 = 2;

/// Header of a modular frame: 256 pixel groups, no loop filters; `alpha` adds the extra channel's fields.
pub(super) fn modular_frame_header(sections: &[usize], alpha: bool, role: FrameRole) -> BitSink {
    let mut out = BitSink::new();
    out.flag(false);
    let (kind, flags) = match role {
        FrameRole::Shown { patches: None, .. } => (REGULAR_FRAME, 0),
        FrameRole::Shown { .. } => (REGULAR_FRAME, FLAG_PATCHES),
        FrameRole::Patches { .. } => (REFERENCE_FRAME, 0),
    };
    out.put(2, kind);
    out.flag(true);
    out.u64_value(flags);
    if !matches!(role, FrameRole::Patches { xyb: Some(_), .. }) {
        out.flag(false); // no YCbCr
    }
    out.put(2, 0);
    if alpha {
        out.put(2, 0);
    }
    out.put(2, 1);
    match role {
        FrameRole::Shown { place, .. } => {
            out.put(2, 0); // one pass
            place.write(alpha, &mut out);
        }
        FrameRole::Patches { width, height, .. } => {
            out.flag(true); // own size
            for side in [width, height] {
                out.u32_dist(side as u32, CROP_DIST);
            }
            out.put(2, PATCH_SLOT);
            out.flag(true); // saved before the colour transform
        }
    }
    out.put(2, 0);
    out.flag(false);
    out.flag(false);
    out.put(2, 0);
    out.put(2, 0);
    out.put(2, 0);
    out.flag(false);
    out.pad_to_byte();
    for &size in sections {
        out.u32_dist(size as u32, [(10, 0), (14, 1024), (22, 17408), (30, 4_211_712)]);
    }
    out.pad_to_byte();
    out
}
