//! A conversion of 8-bit samples described by an ICC profile to 8-bit sRGB that is built once and then applied to any
//! number of pixels with table lookups: per channel tables and a matrix for matrix/TRC profiles, one table for gray
//! profiles, the CIE formula for L*a*b*, and a grid of colours interpolated between its nodes for profiles with lookup
//! tables (RGB and CMYK).
//! A PDF renderer converts every image and fill through one, so building costs once per profile.

use alloc::sync::Arc;

use super::{
    CMYK_CHANNELS, RenderingIntent, XYZ_D50_TO_SRGB,
    convert::Adjust,
    lab::{D50, LabTables},
    parse_with, srgb_encode,
};
use crate::{ColorType, Image, Result, prelude::*, sync::Mutex};

const LEVELS: usize = 256;
/// Fraction bits of the fixed point linear light and matrix (linear light 1.0 is `1 << LINEAR_BITS`).
const LINEAR_BITS: u32 = 14;
const LINEAR_ONE: i32 = 1 << LINEAR_BITS;
/// Nodes per input of the interpolated grid: 33^3 colours for RGB, 17^4 for CMYK.
const RGB_SIDE: usize = 33;
const CMYK_SIDE: usize = 17;
pub(super) const RGB_CHANNELS: usize = 3;
const GRID_BITS: u8 = 16;
const GRID_MAX: f64 = 65535.0;
/// Fraction bits of a node value (8-bit sRGB times 16) and of the position inside a cell.
const NODE_BITS: u32 = 4;
const CELL_BITS: u32 = 12;
/// Room for the stride of an input (at most `CMYK_SIDE^3`) below its position in the sort key of a step.
const STRIDE_BITS: u32 = 13;

/// sRGB in fixed point; the fourth lane only makes it a vector of four.
type Node = [i16; 4];

enum Kind {
    /// The sRGB value of each gray level.
    Gray(Box<[u8; LEVELS]>),
    /// Linear light of each level per channel and the matrix to linear sRGB, both in fixed point, and the sRGB
    /// encoding of each fixed point linear value.
    Matrix {
        linear: Box<[[i32; LEVELS]; RGB_CHANNELS]>,
        to_srgb: [[i32; RGB_CHANNELS]; RGB_CHANNELS],
        encode: Box<[u8]>,
    },
    /// The CIE formula and the sRGB encoding of each fixed point linear value.
    Lab { tables: Box<LabTables>, encode: Box<[u8]> },
    /// sRGB of `side^inputs` evenly spaced device colours (the first input changing slowest), in fixed point, and per
    /// input the offset of the cell each level falls in (scaled by the input's stride) and the position in it.
    Grid {
        nodes: Vec<Node>,
        axes: Vec<[(u32, i32); LEVELS]>,
        strides: [u32; CMYK_CHANNELS],
    },
}

/// Transforms built last by [`SrgbTransform::shared`]: a folder of photos usually shares one profile, and a CMYK grid
/// costs about 10 ms to build.
const SHARED_KEPT: usize = 4;
type SharedEntry = (Box<[u8]>, RenderingIntent, Arc<SrgbTransform>);
static SHARED: Mutex<Vec<SharedEntry>> = Mutex::new(Vec::new());

/// Converts 8-bit samples of the colour space of an ICC profile (gray, RGB or CMYK) to 8-bit sRGB; built once per
/// profile, then cheap per pixel. Out-of-gamut colours are clipped.
pub struct SrgbTransform {
    kind: Kind,
    channels: usize,
}

impl core::fmt::Debug for SrgbTransform {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "SrgbTransform({} channels)", self.channels)
    }
}

impl SrgbTransform {
    /// The transform of `icc` with its perceptual tables.
    pub fn new(icc: &[u8]) -> Result<Self> {
        Self::with_intent(icc, RenderingIntent::default())
    }

    /// [`SrgbTransform::with_intent`] kept for the next call with the same profile and intent (the last few are kept).
    pub(crate) fn shared(icc: &[u8], intent: RenderingIntent) -> Result<Arc<Self>> {
        let found = SHARED
            .lock()
            .iter()
            .find(|(profile, kept, _)| **profile == *icc && *kept == intent)
            .map(|(_, _, transform)| Arc::clone(transform));
        if let Some(transform) = found {
            return Ok(transform);
        }
        let transform = Arc::new(Self::with_intent(icc, intent)?);
        let mut shared = SHARED.lock();
        if shared.len() == SHARED_KEPT {
            shared.remove(0);
        }
        shared.push((icc.into(), intent, Arc::clone(&transform)));
        Ok(transform)
    }

    /// The transform of `icc` with the tables of `intent`.
    pub fn with_intent(icc: &[u8], intent: RenderingIntent) -> Result<Self> {
        let profile = parse_with(icc, intent)?;
        let adjust = Adjust::to_srgb(&profile, icc, intent)?;
        if profile.gray {
            let levels: Vec<u8> = (0..=u8::MAX).collect();
            let image = Image::from_samples(
                LEVELS as u32,
                1,
                8,
                ColorType::Gray,
                levels.iter().map(|&v| u16::from(v)).collect(),
            )?;
            let gray = super::to_srgb_with(&image, icc, intent)?;
            let mut table = Box::new([0; LEVELS]);
            for (slot, value) in table.iter_mut().zip(gray.samples_u16()) {
                *slot = value as u8;
            }
            return Ok(Self {
                kind: Kind::Gray(table),
                channels: 1,
            });
        }
        if profile.lut.is_none() && adjust == Adjust::NONE {
            let fixed = |v: f64| (v * f64::from(LINEAR_ONE)).round() as i32;
            let mut linear = Box::new([[0; LEVELS]; RGB_CHANNELS]);
            for (table, curve) in linear.iter_mut().zip(&profile.curves) {
                for (level, slot) in table.iter_mut().enumerate() {
                    *slot = fixed(curve.eval(level as f64 / (LEVELS - 1) as f64).clamp(0.0, 1.0));
                }
            }
            let to_srgb = core::array::from_fn(|r| {
                core::array::from_fn(|c| {
                    fixed(
                        (0..RGB_CHANNELS)
                            .map(|k| XYZ_D50_TO_SRGB[r][k] * profile.matrix[k][c])
                            .sum::<f64>(),
                    )
                })
            });
            return Ok(Self {
                kind: Kind::Matrix {
                    linear,
                    to_srgb,
                    encode: encode_table(),
                },
                channels: RGB_CHANNELS,
            });
        }
        let (inputs, side) = if profile.cmyk {
            (CMYK_CHANNELS, CMYK_SIDE)
        } else {
            (RGB_CHANNELS, RGB_SIDE)
        };
        let nodes = if let Some(lut) = &profile.lut {
            lut.grid_to_xyz(side)
                .into_iter()
                .map(|xyz| {
                    let xyz = adjust.apply(xyz);
                    let linear = XYZ_D50_TO_SRGB.map(|row| row.iter().zip(&xyz).map(|(m, v)| m * v).sum());
                    node(linear.map(srgb_encode))
                })
                .collect()
        } else {
            let count = side.pow(inputs as u32);
            let mut samples = Vec::with_capacity(count * inputs);
            for index in 0..count {
                for axis in (0..inputs).rev() {
                    let step = (index / side.pow(axis as u32)) % side;
                    samples.push((step as f64 * GRID_MAX / (side - 1) as f64).round() as u16);
                }
            }
            let image = Image::from_samples(count as u32, 1, GRID_BITS, ColorType::Rgb, samples)?;
            super::to_srgb_with(&image, icc, intent)?
                .samples_u16()
                .as_chunks::<RGB_CHANNELS>()
                .0
                .iter()
                .map(|rgb| node(rgb.map(|v| f64::from(v) / GRID_MAX)))
                .collect()
        };
        Ok(Self {
            kind: grid(nodes, side, inputs),
            channels: inputs,
        })
    }

    /// CIE L*a*b* (D50, the ICC 8-bit encoding: L* times 255 / 100, a* and b* plus 128) to sRGB, as an ICC profile
    /// of the Lab colour space describes samples.
    #[must_use]
    pub fn lab() -> Self {
        Self::from_lab(LabTables::new(D50))
    }

    /// [`SrgbTransform::lab`] of a PDF `Lab` colour space, whose L*a*b* is relative to its own `WhitePoint` (XYZ). The
    /// white is adapted to the one of sRGB (Bradford), so L* 100 without a* and b* is always white. An error when
    /// `white` is no colour of a light.
    pub fn lab_with_white_point(white: [f64; 3]) -> Result<Self> {
        Ok(Self::from_lab(LabTables::with_white_of_file(white)?))
    }

    fn from_lab(tables: LabTables) -> Self {
        Self {
            kind: Kind::Lab {
                tables: Box::new(tables),
                encode: encode_table(),
            },
            channels: RGB_CHANNELS,
        }
    }

    /// Samples per input pixel: 1 gray, 3 RGB or Lab, 4 CMYK (ink amounts, 255 full).
    #[must_use]
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Converts the pixels of `input` (`channels` samples each) to sRGB in `output` (three samples each), as many
    /// pixels as both hold.
    pub fn to_rgb(&self, input: &[u8], output: &mut [u8]) {
        let pixels = input
            .chunks_exact(self.channels)
            .zip(output.as_chunks_mut::<RGB_CHANNELS>().0);
        match &self.kind {
            Kind::Gray(table) => {
                for (gray, rgb) in pixels {
                    *rgb = [table[usize::from(gray[0])]; RGB_CHANNELS];
                }
            }
            Kind::Matrix {
                linear,
                to_srgb,
                encode,
            } => {
                for (device, rgb) in pixels {
                    let lin = [0, 1, 2].map(|c| linear[c][usize::from(device[c])]);
                    for (out, row) in rgb.iter_mut().zip(to_srgb) {
                        let sum: i64 = row.iter().zip(&lin).map(|(&m, &l)| i64::from(m) * i64::from(l)).sum();
                        *out = encode[(sum >> LINEAR_BITS).clamp(0, i64::from(LINEAR_ONE)) as usize];
                    }
                }
            }
            Kind::Lab { tables, encode } => {
                for (lab, rgb) in pixels {
                    let linear = tables.linear([lab[0], lab[1], lab[2]]);
                    *rgb = linear.map(|v| encode[(v.clamp(0.0, 1.0) * LINEAR_ONE as f32 + 0.5) as usize]);
                }
            }
            Kind::Grid { nodes, axes, strides } => {
                if self.channels == CMYK_CHANNELS {
                    grid_pixels::<CMYK_CHANNELS>(nodes, axes, strides, pixels);
                } else {
                    grid_pixels::<RGB_CHANNELS>(nodes, axes, strides, pixels);
                }
            }
        }
    }

    /// Gray levels to the gray of sRGB in place (the luminance a soft mask needs); false and nothing changed for a
    /// transform of more than one channel.
    pub fn gray_in_place(&self, samples: &mut [u8]) -> bool {
        let Kind::Gray(table) = &self.kind else {
            return false;
        };
        for v in samples {
            *v = table[usize::from(*v)];
        }
        true
    }
}

/// The 8-bit sRGB encoding of every fixed point linear value.
fn encode_table() -> Box<[u8]> {
    (0..=LINEAR_ONE)
        .map(|i| (srgb_encode(f64::from(i) / f64::from(LINEAR_ONE)) * 255.0 + 0.5) as u8)
        .collect()
}

/// A node of the grid from sRGB values 0..1.
fn node(srgb: [f64; RGB_CHANNELS]) -> Node {
    let [r, g, b] = srgb.map(|v| (v * f64::from(255 << NODE_BITS)).round() as i16);
    [r, g, b, 0]
}

/// A grid of `side` nodes per input: per input and level the offset of the cell the level falls in (its stride times
/// the lower node) and the position inside the cell.
fn grid(nodes: Vec<Node>, side: usize, inputs: usize) -> Kind {
    let mut strides = [0; CMYK_CHANNELS];
    let axes = (0..inputs)
        .map(|axis| {
            let stride = side.pow((inputs - 1 - axis) as u32);
            strides[axis] = stride as u32;
            core::array::from_fn(|level| {
                let position = level as f64 * (side - 1) as f64 / (LEVELS - 1) as f64;
                let low = (position as usize).min(side - 2);
                (
                    (low * stride) as u32,
                    ((position - low as f64) * f64::from(1 << CELL_BITS)).round() as i32,
                )
            })
        })
        .collect();
    Kind::Grid { nodes, axes, strides }
}

/// Interpolates every pixel; a run of equal pixels (flat areas, fills) reuses the colour of the first.
fn grid_pixels<'a, const N: usize>(
    nodes: &[Node],
    axes: &[[(u32, i32); LEVELS]],
    strides: &[u32; CMYK_CHANNELS],
    pixels: impl Iterator<Item = (&'a [u8], &'a mut [u8; RGB_CHANNELS])>,
) {
    let round = 1 << (NODE_BITS - 1);
    let mut last: Option<(&[u8], [u8; RGB_CHANNELS])> = None;
    for (device, rgb) in pixels {
        if let Some((previous, colour)) = last
            && previous == device
        {
            *rgb = colour;
            continue;
        }
        let colour = simplex::<N>(nodes, axes, strides, device).map(|v| ((v + round) >> NODE_BITS).clamp(0, 255) as u8);
        *rgb = colour;
        last = Some((device, colour));
    }
}

/// Simplex interpolation in a grid of `N` inputs (tetrahedral for three, five nodes for CMYK): from the lower corner
/// of the cell, one step along each axis in the order of the largest position first.
#[inline(always)]
fn simplex<const N: usize>(
    nodes: &[Node],
    axes: &[[(u32, i32); LEVELS]],
    strides: &[u32; CMYK_CHANNELS],
    device: &[u8],
) -> [i32; RGB_CHANNELS] {
    let mut index = 0;
    // position and stride in one number, so that ordering the steps needs no branches
    let mut steps = [0_u32; N];
    for axis in 0..N {
        let (offset, position) = axes[axis][usize::from(device[axis])];
        index += offset;
        steps[axis] = (position as u32) << STRIDE_BITS | strides[axis];
    }
    for end in (1..N).rev() {
        for i in 0..end {
            (steps[i], steps[i + 1]) = (steps[i].max(steps[i + 1]), steps[i].min(steps[i + 1]));
        }
    }
    let mut sum = [1 << (CELL_BITS - 1); 4];
    let mut add = |index: u32, weight: i32| {
        for (sum, value) in sum.iter_mut().zip(nodes[index as usize]) {
            *sum += weight * i32::from(value);
        }
    };
    let mut above = 1 << CELL_BITS;
    for step in steps {
        let position = (step >> STRIDE_BITS) as i32;
        add(index, above - position);
        above = position;
        index += step & ((1 << STRIDE_BITS) - 1);
    }
    add(index, above);
    [sum[0], sum[1], sum[2]].map(|v| v >> CELL_BITS)
}
