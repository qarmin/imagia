//! Output lookup tables: `B2A0` (or `B2A1`) of type `mft1` (lut8), `mft2` (lut16) or `mBA ` (lutBtoA), from D50 XYZ to one (gray), three
//! (RGB) or four (CMYK) device channels, evaluated with tetrahedral (XYZ) or multilinear (Lab) interpolation.

use super::{
    CODEC, Curve, be32, fixed,
    lut::{Interpolation, Pcs, identity, interpolate, read_clut, read_curves, short, table_curve},
};
use crate::{Error, Result, prelude::*};

const PCS_INPUTS: usize = 3;
/// Offset of the 3x3 matrix of `mft1` and `mft2`.
const MFT_MATRIX: usize = 12;
pub(super) const MAX_OUTPUTS: usize = 4;

pub(super) struct B2a {
    b_curves: Vec<Curve>,
    matrix: Option<[f64; 12]>,
    m_curves: Vec<Curve>,
    grid: Vec<usize>,
    clut: Vec<f32>,
    a_curves: Vec<Curve>,
    pcs: Pcs,
    outputs: usize,
}

impl B2a {
    pub(super) fn parse(icc: &[u8], intent: super::RenderingIntent) -> Result<Self> {
        let d = intent
            .table(icc, *b"B2A")?
            .ok_or_else(|| Error::unsupported(CODEC, "profile without B2A0 or B2A1"))?;
        let pcs_is_lab = match icc.get(20..24) {
            Some(b"Lab ") => true,
            Some(b"XYZ ") => false,
            _ => return Err(Error::unsupported(CODEC, "profile connection space")),
        };
        match d.get(..4) {
            Some(b"mft1" | b"mft2") => Self::parse_mft(d, pcs_is_lab),
            Some(b"mBA ") => Self::parse_mba(d, pcs_is_lab),
            _ => Err(Error::unsupported(CODEC, "output lookup table type")),
        }
    }

    fn check_channels(inputs: usize, outputs: usize) -> Result<()> {
        if inputs != PCS_INPUTS || !(1..=MAX_OUTPUTS).contains(&outputs) {
            return Err(Error::unsupported(
                CODEC,
                "output lookup table with other than three input and one to four output channels",
            ));
        }
        Ok(())
    }

    fn parse_mft(d: &[u8], pcs_is_lab: bool) -> Result<Self> {
        if d.len() < 52 {
            return Err(Error::corrupt(CODEC, "short lookup table").with_kind(crate::ErrorKind::Truncated));
        }
        let wide = d.starts_with(b"mft2");
        let (inputs, outputs, grid) = (usize::from(d[8]), usize::from(d[9]), usize::from(d[10]));
        Self::check_channels(inputs, outputs)?;
        if grid < 2 {
            return Err(Error::corrupt(CODEC, "lookup table grid below two points"));
        }
        let (in_entries, out_entries, mut at) = if wide {
            (usize::from(short(d, 48)?), usize::from(short(d, 50)?), 52)
        } else {
            (256, 256, 48)
        };
        if in_entries < 2 || out_entries < 2 {
            return Err(Error::corrupt(CODEC, "lookup table curves with fewer than two entries"));
        }
        let mut read = |count: usize| -> Result<Vec<f32>> {
            let size = if wide { 2 } else { 1 };
            let raw = d
                .get(at..at + count * size)
                .ok_or_else(|| Error::corrupt(CODEC, "lookup table outside the tag"))?;
            at += count * size;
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
        let input = read(inputs * in_entries)?;
        let clut_count = grid
            .checked_pow(inputs as u32)
            .and_then(|n| n.checked_mul(outputs))
            .ok_or_else(|| Error::corrupt(CODEC, "lookup table grid"))?;
        let clut = read(clut_count)?;
        let output = read(outputs * out_entries)?;
        let tables = |values: &[f32], entries: usize| -> Vec<Curve> {
            values.chunks(entries).map(|c| table_curve(c.iter().copied())).collect()
        };
        let pcs = match (pcs_is_lab, wide) {
            (true, true) => Pcs::LabLegacy16,
            (true, false) => Pcs::Lab,
            (false, _) => Pcs::Xyz,
        };
        // the matrix comes before the input curves and is only defined for XYZ input
        let matrix = if pcs_is_lab {
            None
        } else {
            let mut m = [0.0; 12];
            for (i, v) in m.iter_mut().take(9).enumerate() {
                *v = fixed(d, MFT_MATRIX + 4 * i)?;
            }
            Some(m)
        };
        Ok(Self {
            b_curves: identity(inputs),
            matrix,
            m_curves: tables(&input, in_entries),
            grid: vec![grid; inputs],
            clut,
            a_curves: tables(&output, out_entries),
            pcs,
            outputs,
        })
    }

    fn parse_mba(d: &[u8], pcs_is_lab: bool) -> Result<Self> {
        let byte = |at: usize| {
            d.get(at)
                .map(|&v| usize::from(v))
                .ok_or_else(|| Error::corrupt(CODEC, "short lutBtoA").with_kind(crate::ErrorKind::Truncated))
        };
        let (inputs, outputs) = (byte(8)?, byte(9)?);
        Self::check_channels(inputs, outputs)?;
        let offset = |at: usize| -> Result<usize> { Ok(be32(d, at)? as usize) };
        let (b_at, matrix_at, m_at, clut_at, a_at) = (offset(12)?, offset(16)?, offset(20)?, offset(24)?, offset(28)?);
        if b_at == 0 {
            return Err(Error::corrupt(CODEC, "lutBtoA without B curves"));
        }
        let matrix = if matrix_at != 0 {
            let mut m = [0.0; 12];
            for (i, v) in m.iter_mut().enumerate() {
                *v = fixed(d, matrix_at.saturating_add(4 * i))?;
            }
            Some(m)
        } else {
            None
        };
        let (grid, clut) = if clut_at != 0 {
            read_clut(d, clut_at, inputs, outputs)?
        } else if outputs == PCS_INPUTS {
            (Vec::new(), Vec::new())
        } else {
            return Err(Error::unsupported(
                CODEC,
                "lutBtoA without CLUT for one or four output channels",
            ));
        };
        Ok(Self {
            b_curves: read_curves(d, b_at, inputs)?,
            matrix,
            m_curves: if m_at != 0 {
                read_curves(d, m_at, inputs)?
            } else {
                Vec::new()
            },
            grid,
            clut,
            a_curves: if a_at != 0 {
                read_curves(d, a_at, outputs)?
            } else {
                identity(outputs)
            },
            pcs: if pcs_is_lab { Pcs::Lab } else { Pcs::Xyz },
            outputs,
        })
    }

    pub(super) fn outputs(&self) -> usize {
        self.outputs
    }

    fn encode_pcs(&self, xyz: [f64; 3]) -> [f64; 3] {
        let encoded = match self.pcs {
            Pcs::Xyz => xyz.map(|c| c * 32768.0 / 65535.0),
            Pcs::Lab | Pcs::LabLegacy16 => {
                let [l, a, b] = xyz_to_lab_d50(xyz);
                match self.pcs {
                    Pcs::LabLegacy16 => [
                        l / 100.0 * 65280.0 / 65535.0,
                        (a + 128.0) * 256.0 / 65535.0,
                        (b + 128.0) * 256.0 / 65535.0,
                    ],
                    _ => [l / 100.0, (a + 128.0) / 255.0, (b + 128.0) / 255.0],
                }
            }
        };
        encoded.map(|c| c.clamp(0.0, 1.0))
    }

    /// `xyz` is D50 XYZ; the result holds the device value 0..1 of the first `outputs()` channels.
    pub(super) fn device_of_xyz(&self, xyz: [f64; 3]) -> [f64; MAX_OUTPUTS] {
        let pcs = self.encode_pcs(xyz);
        let mut v: [f64; 3] = core::array::from_fn(|i| self.b_curves[i].eval(pcs[i]));
        if let Some(m) = &self.matrix {
            v = [0, 1, 2]
                .map(|r| (m[3 * r] * v[0] + m[3 * r + 1] * v[1] + m[3 * r + 2] * v[2] + m[9 + r]).clamp(0.0, 1.0));
        }
        if !self.m_curves.is_empty() {
            v = [0, 1, 2].map(|i| self.m_curves[i].eval(v[i]));
        }
        let mut device = [0.0; MAX_OUTPUTS];
        if self.clut.is_empty() {
            device[..3].copy_from_slice(&v);
        } else {
            let interpolation = match self.pcs {
                Pcs::Xyz => Interpolation::Tetrahedral,
                Pcs::Lab | Pcs::LabLegacy16 => Interpolation::Multilinear,
            };
            device = interpolate(&self.grid, &self.clut, self.outputs, &v, interpolation);
        }
        for (i, slot) in device.iter_mut().enumerate().take(self.outputs) {
            *slot = self.a_curves[i].eval(*slot).clamp(0.0, 1.0);
        }
        device
    }
}

fn xyz_to_lab_d50(xyz: [f64; 3]) -> [f64; 3] {
    const WHITE: [f64; 3] = [0.9642, 1.0, 0.8249];
    let forward = |t: f64| {
        if t > (6.0f64 / 29.0).powi(3) {
            t.cbrt()
        } else {
            t / (3.0 * (6.0f64 / 29.0).powi(2)) + 4.0 / 29.0
        }
    };
    let [fx, fy, fz] = [0, 1, 2].map(|i| forward(xyz[i] / WHITE[i]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}
