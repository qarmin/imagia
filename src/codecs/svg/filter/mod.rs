//! Filter effects: the filter graph the builder resolves from `filter` elements and the executor that applies it
//! to a rendered layer (the semantics of usvg and resvg's `filtra`).

mod blur;
mod build;
mod color_space;
mod convolve;
mod exec;
mod functions;
mod lighting;
mod matrices;
mod morphology;
mod noise;
mod primitives;
mod run;
mod scratch;
mod simple;

pub(super) use run::apply;

/// The ids of the `url(#id)` items in the value of a `filter` property.
pub(super) fn urls(text: &str) -> Vec<&str> {
    functions::parse_list(text)
        .into_iter()
        .flatten()
        .filter_map(|f| match f {
            functions::Function::Url(id) => Some(id),
            _ => None,
        })
        .collect()
}

use alloc::sync::Arc;

use super::{
    raster::BlendMode,
    tree::{Group, Rect},
};

/// A resolved `filter` element: the region and the primitives in document order, all in user space.
pub(in crate::codecs::svg) struct Filter {
    pub region: Rect,
    pub nodes: Vec<Node>,
}

pub(super) struct Node {
    pub primitive: Primitive,
    pub inputs: Vec<Input>,
    pub subregion: Subregion,
    pub linear_rgb: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Input {
    SourceGraphic,
    SourceAlpha,
    Result(usize),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Subregion {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

#[derive(Clone, Copy)]
pub(super) enum CompositeOperator {
    Over,
    In,
    Out,
    Atop,
    Xor,
    Lighter,
    Arithmetic([f32; 4]),
}

#[derive(Clone)]
pub(super) enum TransferFunction {
    Identity,
    Table(Vec<f32>),
    Discrete(Vec<f32>),
    Linear { slope: f32, intercept: f32 },
    Gamma { amplitude: f32, exponent: f32, offset: f32 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeMode {
    Duplicate,
    Wrap,
    Mirror,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Channel {
    Red,
    Green,
    Blue,
    Alpha,
}

pub(super) struct Convolve {
    pub order: [u32; 2],
    pub kernel: Vec<f32>,
    pub divisor: Option<f32>,
    pub bias: f32,
    pub target: [Option<i32>; 2],
    pub edge_mode: EdgeMode,
    pub preserve_alpha: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Turbulence {
    pub base_frequency: [f32; 2],
    pub octaves: i32,
    pub seed: f32,
    pub stitch: bool,
    pub fractal: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Light {
    Distant {
        azimuth: f32,
        elevation: f32,
    },
    Point {
        position: [f32; 3],
    },
    Spot {
        position: [f32; 3],
        points_at: [f32; 3],
        exponent: f32,
        cone: Option<f32>,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Reflection {
    Diffuse { constant: f32 },
    Specular { constant: f32, exponent: f32 },
}

pub(super) struct Lighting {
    pub reflection: Reflection,
    pub surface_scale: f32,
    pub color: [f32; 3],
    pub light: Light,
}

impl Filter {
    /// Kernel values that all convolutions together multiply every pixel with.
    pub(super) fn convolution_values(&self) -> u64 {
        self.nodes
            .iter()
            .map(|node| match &node.primitive {
                Primitive::ConvolveMatrix(c) => c.kernel.len() as u64,
                _ => 0,
            })
            .sum()
    }
}

pub(super) enum Primitive {
    Flood {
        color: [f32; 4],
    },
    Offset {
        dx: f32,
        dy: f32,
    },
    GaussianBlur {
        std_dev: [f32; 2],
    },
    Merge,
    Composite(CompositeOperator),
    Blend(BlendMode),
    ColorMatrix([f32; 20]),
    ComponentTransfer([TransferFunction; 4]),
    Tile,
    Morphology {
        dilate: bool,
        radius: [f32; 2],
    },
    DropShadow {
        dx: f32,
        dy: f32,
        std_dev: [f32; 2],
        color: [f32; 4],
    },
    Turbulence(Turbulence),
    ConvolveMatrix(Convolve),
    DisplacementMap {
        scale: f32,
        channels: [Channel; 2],
    },
    Lighting(Lighting),
    Image(Arc<Group>),
}

/// A rectangle of pixels of a plane, from `x0`, `y0` inclusive to `x1`, `y1` exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Area {
    pub(super) fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0)
    }

    pub(super) fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    /// The byte range of row `y` inside this area for a plane `width` pixels wide.
    pub(super) fn row(&self, y: usize, width: usize) -> core::ops::Range<usize> {
        (y * width + self.x0) * 4..(y * width + self.x1) * 4
    }
}

/// Pixel positions stop here, so that sums and differences of a few of them fit; far outside every plane.
const FARTHEST_PIXEL: f32 = (1u64 << 40) as f32;

/// A whole number of pixels as an integer that is safe to calculate with.
#[inline(always)]
pub(super) fn to_pixel(v: f32) -> i64 {
    v.clamp(-FARTHEST_PIXEL, FARTHEST_PIXEL) as i64
}

pub(super) fn tree_rect(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.width, r.height]
}

impl Area {
    pub(super) fn clip_to(self, other: Self) -> Self {
        Self {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }
}
