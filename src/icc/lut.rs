//! Lookup-table ICC profiles for one-channel (gray), three-channel (RGB) or four-channel (CMYK) input: `A2B0` (or `A2B1`) of type `mft1` (lut8), `mft2` (lut16) or
//! `mAB ` (lutAtoB), evaluated with tetrahedral (RGB) or multilinear interpolation and decoded from Lab or XYZ PCS to D50 XYZ.

use super::{CODEC, Curve, be32, curve, fixed};
use crate::{Error, Result, prelude::*};

#[derive(Clone, Copy)]
pub(super) enum Pcs {
    /// 16-bit legacy Lab encoding of `mft2`: 0xFF00 is L* 100, a* and b* are `v / 256 - 128`.
    LabLegacy16,
    /// 8-bit `mft1` and v4 Lab: L* = 100 v, a* and b* = 255 v - 128.
    Lab,
    /// u1Fixed15: 1.0 is 0x8000.
    Xyz,
}

pub(super) const MAX_INPUTS: usize = 4;
const SUPPORTED_INPUTS: [usize; 3] = [1, 3, MAX_INPUTS];

pub(super) struct Lut {
    a_curves: Vec<Curve>,
    grid: Vec<usize>,
    clut: Vec<f32>,
    m_curves: Vec<Curve>,
    matrix: Option<[f64; 12]>,
    b_curves: Vec<Curve>,
    pcs: Pcs,
}

pub(super) fn short(d: &[u8], at: usize) -> Result<u16> {
    d.get(at..at + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated lookup table").with_kind(crate::ErrorKind::Truncated))
}

pub(super) fn table_curve(values: impl Iterator<Item = f32>) -> Curve {
    Curve::Table(values.map(|v| (v * 65535.0).round() as u16).collect())
}

pub(super) fn read_curves(d: &[u8], mut at: usize, count: usize) -> Result<Vec<Curve>> {
    let mut curves = Vec::with_capacity(count);
    for _ in 0..count {
        let body = d
            .get(at..)
            .ok_or_else(|| Error::corrupt(CODEC, "curve outside the tag"))?;
        let len = match body.get(..4) {
            Some(b"curv") => (be32(body, 8)? as usize).saturating_mul(2).saturating_add(12),
            Some(b"para") => {
                let kind = short(body, 8)?;
                12 + 4 * [1, 3, 4, 5, 7]
                    .get(usize::from(kind))
                    .copied()
                    .ok_or_else(|| Error::unsupported(CODEC, "parametric curve type"))?
            }
            _ => return Err(Error::unsupported(CODEC, "tone curve type")),
        };
        curves.push(curve(body.get(..len).ok_or_else(|| {
            Error::corrupt(CODEC, "short curve").with_kind(crate::ErrorKind::Truncated)
        })?)?);
        at += len.div_ceil(4) * 4;
    }
    Ok(curves)
}

/// The CLUT of a `lutAtoB` or `lutBtoA` tag at `clut_at`: the grid points per input and the samples scaled to 0..1.
pub(super) fn read_clut(d: &[u8], clut_at: usize, inputs: usize, outputs: usize) -> Result<(Vec<usize>, Vec<f32>)> {
    let points = d
        .get(clut_at..clut_at.saturating_add(20))
        .ok_or_else(|| Error::corrupt(CODEC, "short CLUT").with_kind(crate::ErrorKind::Truncated))?;
    let grid: Vec<usize> = points[..inputs].iter().map(|&g| usize::from(g)).collect();
    if grid.iter().any(|&g| g < 2) {
        return Err(Error::corrupt(CODEC, "CLUT grid below two points"));
    }
    let precision = points[16];
    let count = grid
        .iter()
        .try_fold(outputs, |n, &g| n.checked_mul(g))
        .ok_or_else(|| Error::corrupt(CODEC, "CLUT size"))?;
    let raw = d
        .get(clut_at + 20..)
        .and_then(|rest| rest.get(..count.checked_mul(usize::from(precision))?))
        .ok_or_else(|| Error::corrupt(CODEC, "CLUT outside the tag"))?;
    let clut = match precision {
        1 => raw.iter().map(|&b| f32::from(b) / 255.0).collect(),
        2 => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::from(u16::from_be_bytes([c[0], c[1]])) / 65535.0)
            .collect(),
        _ => return Err(Error::unsupported(CODEC, "CLUT precision")),
    };
    Ok((grid, clut))
}

/// How the nodes around a colour are weighted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Interpolation {
    Multilinear,
    /// Along the diagonal of the cell: for RGB and XYZ inputs, whose grays lie on it and stay neutral in a small grid.
    Tetrahedral,
}

const DIAGONAL_GRAY_INPUTS: usize = 3;

/// Interpolation in a CLUT of `grid.len()` inputs and `outputs` (at most four) outputs.
pub(super) fn interpolate(
    grid: &[usize],
    clut: &[f32],
    outputs: usize,
    v: &[f64],
    interpolation: Interpolation,
) -> [f64; MAX_INPUTS] {
    let n = grid.len();
    let mut base = 0;
    let mut axes = [(0f64, 0usize); MAX_INPUTS];
    let mut stride = outputs;
    for i in (0..n).rev() {
        let g = grid[i];
        // non-negative after the clamp, so the cast floors
        let pos = v[i].clamp(0.0, 1.0) * (g - 1) as f64;
        let lo = (pos as usize).min(g - 2);
        base += lo * stride;
        axes[i] = (pos - lo as f64, stride);
        stride *= g;
    }
    let axes = &mut axes[..n];
    let mut out = [0f64; MAX_INPUTS];
    let mut add = |weight: f64, index: usize| {
        if weight != 0.0 {
            for (slot, &value) in out.iter_mut().zip(&clut[index..index + outputs]) {
                *slot += weight * f64::from(value);
            }
        }
    };
    if interpolation == Interpolation::Tetrahedral {
        axes.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut index = base;
        let mut above = 1.0;
        for &(frac, step) in axes.iter() {
            add(above - frac, index);
            above = frac;
            index += step;
        }
        add(above, index);
    } else {
        for corner in 0..1usize << n {
            let mut weight = 1.0;
            let mut index = base;
            for (i, &(frac, step)) in axes.iter().enumerate() {
                if (corner >> i) & 1 == 1 {
                    weight *= frac;
                    index += step;
                } else {
                    weight *= 1.0 - frac;
                }
            }
            add(weight, index);
        }
    }
    out
}

pub(super) fn identity(count: usize) -> Vec<Curve> {
    (0..count).map(|_| Curve::Identity).collect()
}

impl Lut {
    pub(super) fn parse(icc: &[u8], intent: super::RenderingIntent) -> Result<Self> {
        let d = intent
            .table(icc, *b"A2B")?
            .ok_or_else(|| Error::unsupported(CODEC, "profile without matrix and tone curves or A2B0"))?;
        let pcs_is_lab = match icc.get(20..24) {
            Some(b"Lab ") => true,
            Some(b"XYZ ") => false,
            _ => return Err(Error::unsupported(CODEC, "profile connection space")),
        };
        match d.get(..4) {
            Some(b"mft1" | b"mft2") => Self::parse_mft(d, pcs_is_lab),
            Some(b"mAB ") => Self::parse_mab(d, pcs_is_lab),
            _ => Err(Error::unsupported(CODEC, "lookup table type")),
        }
    }

    fn parse_mft(d: &[u8], pcs_is_lab: bool) -> Result<Self> {
        if d.len() < 52 {
            return Err(Error::corrupt(CODEC, "short lookup table").with_kind(crate::ErrorKind::Truncated));
        }
        let wide = d.starts_with(b"mft2");
        let (inputs, outputs, grid) = (usize::from(d[8]), usize::from(d[9]), usize::from(d[10]));
        if !SUPPORTED_INPUTS.contains(&inputs) || outputs != 3 || grid < 2 {
            return Err(Error::unsupported(
                CODEC,
                "lookup table with other than one, three or four input and three output channels",
            ));
        }
        let (in_entries, out_entries, mut at) = if wide {
            (usize::from(short(d, 48)?), usize::from(short(d, 50)?), 52)
        } else {
            (256, 256, 48)
        };
        if in_entries < 2 || out_entries < 2 {
            return Err(Error::corrupt(CODEC, "lookup table curves with fewer than two entries"));
        }
        let read = |count: usize, at: &mut usize| -> Result<Vec<f32>> {
            let size = if wide { 2 } else { 1 };
            let raw = d
                .get(*at..)
                .and_then(|rest| rest.get(..count.checked_mul(size)?))
                .ok_or_else(|| Error::corrupt(CODEC, "lookup table outside the tag"))?;
            *at += count * size;
            Ok(if wide {
                raw.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| f32::from(u16::from_be_bytes([c[0], c[1]])) / 65535.0)
                    .collect()
            } else {
                raw.iter().map(|&b| f32::from(b) / 255.0).collect()
            })
        };
        let input = read(inputs * in_entries, &mut at)?;
        let clut_count = grid
            .checked_pow(inputs as u32)
            .and_then(|n| n.checked_mul(3))
            .ok_or_else(|| Error::corrupt(CODEC, "lookup table grid"))?;
        let clut = read(clut_count, &mut at)?;
        let output = read(3 * out_entries, &mut at)?;
        let a_curves = input
            .chunks(in_entries)
            .map(|c| table_curve(c.iter().copied()))
            .collect();
        let b_curves = output
            .chunks(out_entries)
            .map(|c| table_curve(c.iter().copied()))
            .collect();
        let pcs = match (pcs_is_lab, wide) {
            (true, true) => Pcs::LabLegacy16,
            (true, false) => Pcs::Lab,
            (false, _) => Pcs::Xyz,
        };
        Ok(Self {
            a_curves,
            grid: vec![grid; inputs],
            clut,
            m_curves: Vec::new(),
            matrix: None,
            b_curves,
            pcs,
        })
    }

    fn parse_mab(d: &[u8], pcs_is_lab: bool) -> Result<Self> {
        let (inputs, outputs) = (
            usize::from(
                *d.get(8)
                    .ok_or_else(|| Error::corrupt(CODEC, "short lutAtoB").with_kind(crate::ErrorKind::Truncated))?,
            ),
            usize::from(
                *d.get(9)
                    .ok_or_else(|| Error::corrupt(CODEC, "short lutAtoB").with_kind(crate::ErrorKind::Truncated))?,
            ),
        );
        if !SUPPORTED_INPUTS.contains(&inputs) || outputs != 3 {
            return Err(Error::unsupported(
                CODEC,
                "lookup table with other than one, three or four input and three output channels",
            ));
        }
        let offset = |at: usize| -> Result<usize> { Ok(be32(d, at)? as usize) };
        let (b_at, matrix_at, m_at, clut_at, a_at) = (offset(12)?, offset(16)?, offset(20)?, offset(24)?, offset(28)?);
        if b_at == 0 {
            return Err(Error::corrupt(CODEC, "lutAtoB without B curves"));
        }
        let b_curves = read_curves(d, b_at, 3)?;
        let matrix = if matrix_at != 0 {
            let mut m = [0.0; 12];
            for (i, v) in m.iter_mut().enumerate() {
                *v = fixed(d, matrix_at.saturating_add(4 * i))?;
            }
            Some(m)
        } else {
            None
        };
        let m_curves = if m_at != 0 {
            read_curves(d, m_at, 3)?
        } else {
            Vec::new()
        };
        let a_curves = if a_at != 0 {
            read_curves(d, a_at, inputs)?
        } else {
            identity(inputs)
        };
        let (grid, clut) = if clut_at != 0 {
            read_clut(d, clut_at, inputs, 3)?
        } else {
            if inputs != 3 {
                return Err(Error::unsupported(
                    CODEC,
                    "lookup table without CLUT for other than three channels",
                ));
            }
            (Vec::new(), Vec::new())
        };
        Ok(Self {
            a_curves,
            grid,
            clut,
            m_curves,
            matrix,
            b_curves,
            pcs: if pcs_is_lab { Pcs::Lab } else { Pcs::Xyz },
        })
    }

    fn interpolation(&self) -> Interpolation {
        if self.inputs() == DIAGONAL_GRAY_INPUTS {
            Interpolation::Tetrahedral
        } else {
            Interpolation::Multilinear
        }
    }

    fn interpolate(&self, v: &[f64]) -> [f64; 3] {
        if self.clut.is_empty() {
            return [v[0], v[1], v[2]];
        }
        let [a, b, c, _] = interpolate(&self.grid, &self.clut, 3, v, self.interpolation());
        [a, b, c]
    }

    /// `input` is the device value 0..1 per channel; the result is D50 XYZ.
    pub(super) fn inputs(&self) -> usize {
        self.a_curves.len()
    }

    pub(super) fn to_xyz(&self, input: &[f64]) -> [f64; 3] {
        let mut curved = [0f64; MAX_INPUTS];
        for (i, slot) in curved.iter_mut().enumerate().take(input.len()) {
            *slot = self.a_curves.get(i).map_or(input[i], |c| c.eval(input[i]));
        }
        self.finish(self.interpolate(&curved[..input.len()]))
    }

    /// `to_xyz` of every node of a regular grid with `side` levels per input (the first input changing slowest).
    /// Multilinear interpolation is separable, so the colour table of a CMYK profile is resampled one input at a time instead
    /// of summing all corners of a cell for every node.
    pub(super) fn grid_to_xyz(&self, side: usize) -> Vec<[f64; 3]> {
        let inputs = self.inputs();
        let level = |step: usize| step as f64 / (side - 1) as f64;
        if self.interpolation() == Interpolation::Tetrahedral || self.clut.is_empty() {
            let count = side.pow(inputs as u32);
            return (0..count)
                .map(|index| {
                    let input: Vec<f64> = (0..inputs)
                        .map(|axis| level(index / side.pow((inputs - 1 - axis) as u32) % side))
                        .collect();
                    self.to_xyz(&input)
                })
                .collect();
        }
        let mut dims: Vec<usize> = self.grid.clone();
        let mut table: Vec<f64> = self.clut.iter().map(|&v| f64::from(v)).collect();
        for axis in 0..inputs {
            let g = dims[axis];
            let outer: usize = dims[..axis].iter().product();
            let inner: usize = dims[axis + 1..].iter().product::<usize>() * 3;
            let cells: Vec<(usize, f64)> = (0..side)
                .map(|step| {
                    let x = level(step);
                    let curved = self.a_curves.get(axis).map_or(x, |c| c.eval(x));
                    // non-negative after the clamp, so the cast floors
                    let pos = curved.clamp(0.0, 1.0) * (g - 1) as f64;
                    let lo = (pos as usize).min(g - 2);
                    (lo, pos - lo as f64)
                })
                .collect();
            let mut next = Vec::with_capacity(outer * side * inner);
            for o in 0..outer {
                let block = &table[o * g * inner..(o + 1) * g * inner];
                for &(lo, frac) in &cells {
                    let low = &block[lo * inner..(lo + 1) * inner];
                    let high = &block[(lo + 1) * inner..(lo + 2) * inner];
                    next.extend(low.iter().zip(high).map(|(a, b)| a * (1.0 - frac) + b * frac));
                }
            }
            dims[axis] = side;
            table = next;
        }
        table.as_chunks::<3>().0.iter().map(|&v| self.finish(v)).collect()
    }

    /// The stages after the colour table: matrix curves, matrix, output curves and the PCS encoding, to D50 XYZ.
    fn finish(&self, mut v: [f64; 3]) -> [f64; 3] {
        if !self.m_curves.is_empty() {
            v = [0, 1, 2].map(|i| self.m_curves[i].eval(v[i]));
        }
        if let Some(m) = &self.matrix {
            v = [0, 1, 2]
                .map(|r| (m[3 * r] * v[0] + m[3 * r + 1] * v[1] + m[3 * r + 2] * v[2] + m[9 + r]).clamp(0.0, 1.0));
        }
        v = [0, 1, 2].map(|i| self.b_curves[i].eval(v[i]).clamp(0.0, 1.0));
        match self.pcs {
            Pcs::Xyz => v.map(|c| c * 65535.0 / 32768.0),
            Pcs::Lab | Pcs::LabLegacy16 => {
                let (l, a, b) = match self.pcs {
                    Pcs::LabLegacy16 => (
                        v[0] * 65535.0 / 65280.0 * 100.0,
                        v[1] * 65535.0 / 256.0 - 128.0,
                        v[2] * 65535.0 / 256.0 - 128.0,
                    ),
                    _ => (v[0] * 100.0, v[1] * 255.0 - 128.0, v[2] * 255.0 - 128.0),
                };
                lab_to_xyz_d50(l, a, b)
            }
        }
    }
}

pub(super) fn lab_to_xyz_d50(l: f64, a: f64, b: f64) -> [f64; 3] {
    const WHITE: [f64; 3] = [0.9642, 1.0, 0.8249];
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inverse = |t: f64| {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    };
    [WHITE[0] * inverse(fx), WHITE[1] * inverse(fy), WHITE[2] * inverse(fz)]
}
