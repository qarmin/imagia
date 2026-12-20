//! Array-based multiple component transformation of T.801 (JPEG 2000 Part 2) annex J: MCT arrays, MCC collections and
//! the MCO stage order. Irreversible decorrelation stages and dependency stages (both kinds) with offsets are decoded;
//! reversible decorrelation is refused.

use super::{
    codestream::{corrupt, unsupported},
    tile::Planes,
};
use crate::{Result, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrayKind {
    Dependency,
    Decorrelation,
    Offset,
}

#[derive(Clone, Debug)]
struct Array {
    index: u8,
    kind: ArrayKind,
    values: Vec<f64>,
}

/// One component collection of an MCC segment.
#[derive(Clone, Debug)]
struct Part {
    decorrelation: bool,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    matrix: u8,
    offset: u8,
    reversible: bool,
}

#[derive(Clone, Debug)]
struct Collection {
    index: u8,
    parts: Vec<Part>,
}

/// The MCT, MCC and MCO segments of a header.
#[derive(Clone, Debug, Default)]
pub(super) struct Markers {
    arrays: Vec<Array>,
    collections: Vec<Collection>,
    stages: Vec<u8>,
}

struct Reader<'a> {
    d: &'a [u8],
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if self.d.len() < n {
            return Err(
                corrupt("truncated multiple component transform segment").with_kind(crate::ErrorKind::Truncated)
            );
        }
        let (head, rest) = self.d.split_at(n);
        self.d = rest;
        Ok(head)
    }

    fn uint(&mut self, n: usize) -> Result<usize> {
        Ok(self.take(n)?.iter().fold(0, |v, &b| (v << 8) | usize::from(b)))
    }
}

impl Markers {
    /// Reads an MCT (0x74), MCC (0x75) or MCO (0x77) segment body.
    pub(super) fn read(&mut self, marker: u8, body: &[u8]) -> Result<()> {
        let mut r = Reader { d: body };
        match marker {
            0x74 => {
                let (z, i, y) = (r.uint(2)?, r.uint(2)?, r.uint(2)?);
                if z != 0 || y != 0 {
                    return Err(unsupported("MCT arrays split over several segments"));
                }
                let kind = match (i >> 8) & 3 {
                    0 => ArrayKind::Dependency,
                    1 => ArrayKind::Decorrelation,
                    2 => ArrayKind::Offset,
                    _ => return Err(corrupt("MCT array type")),
                };
                let size = [2, 4, 4, 8][(i >> 10) & 3];
                if !r.d.len().is_multiple_of(size) {
                    return Err(corrupt("MCT array length"));
                }
                let values =
                    r.d.chunks_exact(size)
                        .map(|c| match ((i >> 10) & 3, c) {
                            (0, &[a, b]) => f64::from(i16::from_be_bytes([a, b])),
                            (1, &[a, b, c, d]) => f64::from(i32::from_be_bytes([a, b, c, d])),
                            (2, &[a, b, c, d]) => f64::from(f32::from_be_bytes([a, b, c, d])),
                            (_, c) => f64::from_be_bytes(c.try_into().unwrap_or_default()),
                        })
                        .collect();
                let index = (i & 0xFF) as u8;
                self.arrays.retain(|a| a.index != index);
                self.arrays.push(Array { index, kind, values });
            }
            0x75 => {
                let z = r.uint(2)?;
                let index = r.uint(1)? as u8;
                let (y, count) = (r.uint(2)?, r.uint(2)?);
                if z != 0 || y != 0 {
                    return Err(unsupported("MCC collections split over several segments"));
                }
                let mut parts = Vec::with_capacity(count.min(64));
                for _ in 0..count {
                    let kind = r.uint(1)?;
                    let list = |r: &mut Reader| -> Result<Vec<usize>> {
                        let n = r.uint(2)?;
                        let width = if n & 0x8000 != 0 { 2 } else { 1 };
                        (0..n & 0x7FFF).map(|_| r.uint(width)).collect()
                    };
                    let inputs = list(&mut r)?;
                    let outputs = list(&mut r)?;
                    let t = r.uint(3)?;
                    parts.push(Part {
                        decorrelation: kind & 3 == 1,
                        inputs,
                        outputs,
                        matrix: (t & 0xFF) as u8,
                        offset: ((t >> 8) & 0xFF) as u8,
                        reversible: (t >> 16) & 1 == 1,
                    });
                }
                self.collections.retain(|c| c.index != index);
                self.collections.push(Collection { index, parts });
            }
            _ => {
                let n = r.uint(1)?;
                self.stages = r.take(n)?.to_vec();
            }
        }
        Ok(())
    }

    fn array(&self, index: u8, kind: ArrayKind) -> Result<Option<&[f64]>> {
        if index == 0 {
            return Ok(None);
        }
        self.arrays
            .iter()
            .find(|a| a.index == index && a.kind == kind)
            .map(|a| Some(a.values.as_slice()))
            .ok_or_else(|| corrupt(format!("MCC refers to a missing MCT array {index}")))
    }

    /// Applies the inverse transform stages in MCO order to a decoded tile; the result is floating point.
    pub(super) fn inverse(&self, planes: &mut Planes) -> Result<()> {
        let mut p: Vec<Vec<f32>> = match core::mem::replace(planes, Planes::Float(Vec::new())) {
            Planes::Int(p) => p
                .into_iter()
                .map(|c| c.into_iter().map(|v| v as f32).collect())
                .collect(),
            Planes::Float(p) => p,
        };
        for &stage in &self.stages {
            let collection = self
                .collections
                .iter()
                .find(|c| c.index == stage)
                .ok_or_else(|| corrupt(format!("MCO names a missing MCC collection {stage}")))?;
            for part in &collection.parts {
                if part.decorrelation && part.reversible {
                    return Err(unsupported("reversible decorrelation multiple component transforms"));
                }
                let (n_in, n_out) = (part.inputs.len(), part.outputs.len());
                if part.inputs.iter().chain(&part.outputs).any(|&c| c >= p.len()) {
                    return Err(corrupt("MCC component index"));
                }
                let len = p[part.inputs.first().copied().unwrap_or(0)].len();
                if part.inputs.iter().chain(&part.outputs).any(|&c| p[c].len() != len) {
                    return Err(unsupported("multiple component transform of subsampled components"));
                }
                let offset = self.array(part.offset, ArrayKind::Offset)?;
                if offset.is_some_and(|o| o.len() != n_out) {
                    return Err(corrupt("MCT offset size"));
                }
                let mut out = if part.decorrelation {
                    let matrix = self.array(part.matrix, ArrayKind::Decorrelation)?;
                    if matrix.is_some_and(|m| m.len() != n_in * n_out) || (matrix.is_none() && n_in != n_out) {
                        return Err(corrupt("MCT matrix size"));
                    }
                    decorrelate(&p, &part.inputs, len, n_out, matrix)
                } else {
                    let triangle = self.array(part.matrix, ArrayKind::Dependency)?;
                    let expected = if part.reversible {
                        n_in * (n_in + 1) / 2 - 1
                    } else {
                        n_in * (n_in - 1) / 2
                    };
                    if n_in != n_out || n_in == 0 || triangle.is_some_and(|t| t.len() != expected) {
                        return Err(corrupt("MCT dependency array size"));
                    }
                    if part.reversible && triangle.is_some_and(|t| t.iter().any(|v| v.fract() != 0.0)) {
                        return Err(corrupt("reversible MCT dependency array with fractional values"));
                    }
                    undo_dependency(&p, &part.inputs, len, triangle, part.reversible)?
                };
                if let Some(offset) = offset {
                    for (row, &add) in out.iter_mut().zip(offset) {
                        for v in row.iter_mut() {
                            *v += add as f32;
                        }
                    }
                }
                for (&c, samples) in part.outputs.iter().zip(out) {
                    p[c] = samples;
                }
            }
        }
        *planes = Planes::Float(p);
        Ok(())
    }

    pub(super) fn has_stages(&self) -> bool {
        !self.stages.is_empty()
    }
}

fn decorrelate(p: &[Vec<f32>], inputs: &[usize], len: usize, n_out: usize, matrix: Option<&[f64]>) -> Vec<Vec<f32>> {
    let n_in = inputs.len();
    (0..n_out)
        .map(|o| {
            (0..len)
                .map(|k| match matrix {
                    Some(m) => (0..n_in)
                        .map(|i| m[o * n_in + i] * f64::from(p[inputs[i]][k]))
                        .sum::<f64>() as f32,
                    None => p[inputs[o]][k],
                })
                .collect()
        })
        .collect()
}

/// Inverse dependency (prediction) transform: output i adds a prediction from the already reconstructed outputs
/// 0..i. The lower triangular array is stored row by row; irreversible rows hold only the coefficients below the
/// unit diagonal, reversible rows 1.. also end with the diagonal entry, which divides the prediction (rounded).
fn undo_dependency(
    p: &[Vec<f32>],
    inputs: &[usize],
    len: usize,
    triangle: Option<&[f64]>,
    reversible: bool,
) -> Result<Vec<Vec<f32>>> {
    let mut out: Vec<Vec<f32>> = Vec::with_capacity(inputs.len());
    let mut at = 0;
    for (i, &c) in inputs.iter().enumerate() {
        let row = match triangle {
            Some(t) if i > 0 => {
                let n = if reversible { i + 1 } else { i };
                let row = &t[at..at + n];
                at += n;
                row
            }
            _ => &[],
        };
        let divisor = if reversible {
            row.get(i).copied().unwrap_or(1.0)
        } else {
            1.0
        };
        if divisor == 0.0 {
            return Err(corrupt("reversible MCT dependency divisor 0"));
        }
        let samples = (0..len)
            .map(|k| {
                let prediction: f64 = row.iter().take(i).zip(&out).map(|(t, y)| t * f64::from(y[k])).sum();
                let x = f64::from(p[c][k]);
                (if reversible {
                    x + ((prediction + (divisor / 2.0).floor()) / divisor).floor()
                } else {
                    x + prediction
                }) as f32
            })
            .collect();
        out.push(samples);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(markers: &mut Markers, marker: u8, body: &[u8]) {
        markers.read(marker, body).unwrap();
    }

    #[test]
    fn decorrelation_stage_with_offsets() {
        let mut m = Markers::default();
        // index 1, decorrelation, float32: [[1, 0.5], [0, 2]]
        let mut mct = vec![0, 0, 0x09, 0x01, 0, 0];
        for v in [1.0_f32, 0.5, 0.0, 2.0] {
            mct.extend_from_slice(&v.to_be_bytes());
        }
        segment(&mut m, 0x74, &mct);
        // index 2, offset, int16: [100, -3]
        segment(&mut m, 0x74, &[0, 0, 0x02, 0x02, 0, 0, 0, 100, 0xFF, 0xFD]);
        // collection 5: array decorrelation of components 1, 0 into 0, 1, matrix 1, offset 2, irreversible
        segment(&mut m, 0x75, &[0, 0, 5, 0, 0, 0, 1, 1, 0, 2, 1, 0, 0, 2, 0, 1, 0, 2, 1]);
        segment(&mut m, 0x77, &[1, 5]);
        let mut planes = Planes::Int(vec![vec![10, 20], vec![4, -6], vec![7, 7]]);
        m.inverse(&mut planes).unwrap();
        let Planes::Float(p) = planes else {
            panic!("float planes expected")
        };
        // out0 = 1 * c1 + 0.5 * c0 + 100, out1 = 2 * c0 - 3, component 2 untouched
        assert_eq!(p, vec![vec![109.0, 104.0], vec![17.0, 37.0], vec![7.0, 7.0]]);
    }

    #[test]
    fn irreversible_dependency_stage() {
        let mut m = Markers::default();
        // index 4, dependency, float32: a10 = 0.5, a20 = 1, a21 = -1
        let mut mct = vec![0, 0, 0x08, 0x04, 0, 0];
        for v in [0.5_f32, 1.0, -1.0] {
            mct.extend_from_slice(&v.to_be_bytes());
        }
        segment(&mut m, 0x74, &mct);
        segment(
            &mut m,
            0x75,
            &[0, 0, 2, 0, 0, 0, 1, 0, 0, 3, 0, 1, 2, 0, 3, 0, 1, 2, 0, 0, 4],
        );
        segment(&mut m, 0x77, &[1, 2]);
        let mut planes = Planes::Int(vec![vec![10, 0], vec![4, 1], vec![7, 2]]);
        m.inverse(&mut planes).unwrap();
        let Planes::Float(p) = planes else {
            panic!("float planes expected")
        };
        assert_eq!(p, vec![vec![10.0, 0.0], vec![9.0, 1.0], vec![8.0, 1.0]]);
    }

    #[test]
    fn reversible_dependency_stage_with_offsets() {
        let mut m = Markers::default();
        // index 3, dependency, int16 rows [1 | 2], [1, 1 | 4] (last entry of each row divides)
        segment(&mut m, 0x74, &[0, 0, 0x00, 0x03, 0, 0, 0, 1, 0, 2, 0, 1, 0, 1, 0, 4]);
        segment(&mut m, 0x74, &[0, 0, 0x02, 0x06, 0, 0, 0, 0, 0, 0, 0, 1]);
        segment(
            &mut m,
            0x75,
            &[0, 0, 1, 0, 0, 0, 1, 0, 0, 3, 0, 1, 2, 0, 3, 0, 1, 2, 1, 6, 3],
        );
        segment(&mut m, 0x77, &[1, 1]);
        let mut planes = Planes::Int(vec![vec![10, -7], vec![3, 0], vec![-2, 5]]);
        m.inverse(&mut planes).unwrap();
        let Planes::Float(p) = planes else {
            panic!("float planes expected")
        };
        // y1 = x1 + floor((y0 + 1) / 2), y2 = x2 + floor((y0 + y1 + 2) / 4) + 1
        assert_eq!(p, vec![vec![10.0, -7.0], vec![8.0, -3.0], vec![4.0, 4.0]]);
    }

    #[test]
    fn reversible_decorrelation_and_missing_arrays_are_refused() {
        let planes = || Planes::Int(vec![vec![1], vec![2]]);
        let mut m = Markers::default();
        segment(&mut m, 0x75, &[0, 0, 1, 0, 0, 0, 1, 1, 0, 2, 0, 1, 0, 2, 0, 1, 1, 0, 0]);
        segment(&mut m, 0x77, &[1, 1]);
        assert!(m.inverse(&mut planes()).is_err());
        let mut m = Markers::default();
        segment(&mut m, 0x75, &[0, 0, 1, 0, 0, 0, 1, 1, 0, 2, 0, 1, 0, 2, 0, 1, 0, 0, 7]);
        segment(&mut m, 0x77, &[1, 1]);
        assert!(m.inverse(&mut planes()).is_err());
        let mut m = Markers::default();
        segment(&mut m, 0x75, &[0, 0, 1, 0, 0, 0, 1, 0, 0, 2, 0, 1, 0, 2, 0, 1, 0, 0, 7]);
        segment(&mut m, 0x77, &[1, 1]);
        assert!(m.inverse(&mut planes()).is_err());
        assert!(Markers::default().read(0x74, &[0, 1, 0, 0, 0, 0]).is_err());
    }
}
