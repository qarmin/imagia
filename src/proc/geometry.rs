use crate::{Error, Image, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Bilinear,
}

/// A 3x3 homogeneous transform of pixel coordinates (row major); affine transforms have the last row `0 0 1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection(pub [f64; 9]);

impl Projection {
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);

    pub fn translation(tx: f64, ty: f64) -> Self {
        Self([1.0, 0.0, tx, 0.0, 1.0, ty, 0.0, 0.0, 1.0])
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Self([sx, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 1.0])
    }

    /// Rotation by `radians` (clockwise on screen, y down) about the origin.
    pub fn rotation(radians: f64) -> Self {
        let (s, c) = radians.sin_cos();
        Self([c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0])
    }

    /// Rotation about the point (`cx`, `cy`).
    pub fn rotation_about(radians: f64, cx: f64, cy: f64) -> Self {
        Self::translation(cx, cy)
            .then(Self::rotation(radians))
            .then(Self::translation(-cx, -cy))
    }

    pub fn shear(kx: f64, ky: f64) -> Self {
        Self([1.0, kx, 0.0, ky, 1.0, 0.0, 0.0, 0.0, 1.0])
    }

    /// The transform that maps with `self` first applied after `inner`: `self * inner`, so `a.then(b)` applies `b` first.
    pub fn then(self, inner: Self) -> Self {
        let (a, b) = (self.0, inner.0);
        let mut m = [0.0; 9];
        for r in 0..3 {
            for c in 0..3 {
                m[r * 3 + c] = (0..3).map(|k| a[r * 3 + k] * b[k * 3 + c]).sum();
            }
        }
        Self(m)
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.0;
        let w = m[6] * x + m[7] * y + m[8];
        ((m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w)
    }

    pub fn inverse(&self) -> Option<Self> {
        let m = &self.0;
        let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
            + m[2] * (m[3] * m[7] - m[4] * m[6]);
        if det.abs() < 1e-12 {
            return None;
        }
        let i = 1.0 / det;
        Some(Self([
            (m[4] * m[8] - m[5] * m[7]) * i,
            (m[2] * m[7] - m[1] * m[8]) * i,
            (m[1] * m[5] - m[2] * m[4]) * i,
            (m[5] * m[6] - m[3] * m[8]) * i,
            (m[0] * m[8] - m[2] * m[6]) * i,
            (m[2] * m[3] - m[0] * m[5]) * i,
            (m[3] * m[7] - m[4] * m[6]) * i,
            (m[1] * m[6] - m[0] * m[7]) * i,
            (m[0] * m[4] - m[1] * m[3]) * i,
        ]))
    }

    /// The projective transform that maps the four points `from` to `to` (none three collinear), `None` if degenerate.
    pub fn from_points(from: [(f64, f64); 4], to: [(f64, f64); 4]) -> Option<Self> {
        let mut a = [[0.0_f64; 9]; 8];
        for (i, (&(x, y), &(u, v))) in from.iter().zip(&to).enumerate() {
            a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
            a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
        }
        for col in 0..8 {
            let pivot = (col..8).max_by(|&p, &q| a[p][col].abs().total_cmp(&a[q][col].abs()))?;
            if a[pivot][col].abs() < 1e-12 {
                return None;
            }
            a.swap(col, pivot);
            let p = a[col];
            for row in 0..8 {
                if row != col {
                    let f = a[row][col] / p[col];
                    for k in col..9 {
                        a[row][k] -= f * p[k];
                    }
                }
            }
        }
        let s: Vec<f64> = (0..8).map(|i| a[i][8] / a[i][i]).collect();
        Some(Self([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], 1.0]))
    }
}

/// Resamples `image` into a `size` (width, height) image: pixel `p` of the source lands at `transform.apply(p)`.
/// Destination pixels that map outside the source get `fill` (one value per channel, missing ones are 0).
pub fn warp(
    image: &Image,
    transform: &Projection,
    interpolation: Interpolation,
    size: (u32, u32),
    fill: &[u16],
) -> Result<Image> {
    let inverse = transform
        .inverse()
        .ok_or_else(|| Error::InvalidArgument("warp: the transform is not invertible".into()))?;
    warp_with(
        image,
        |x, y| {
            let (sx, sy) = inverse.apply(x + 0.5, y + 0.5);
            (sx - 0.5, sy - 0.5)
        },
        interpolation,
        size,
        fill,
    )
}

/// [`warp`] with the rows spread over up to `threads` threads (0 means all CPUs, same result).
pub fn warp_parallel(
    image: &Image,
    transform: &Projection,
    interpolation: Interpolation,
    size: (u32, u32),
    fill: &[u16],
    threads: usize,
) -> Result<Image> {
    let inverse = transform
        .inverse()
        .ok_or_else(|| Error::InvalidArgument("warp: the transform is not invertible".into()))?;
    warp_with_parallel(
        image,
        |x, y| {
            let (sx, sy) = inverse.apply(x + 0.5, y + 0.5);
            (sx - 0.5, sy - 0.5)
        },
        interpolation,
        size,
        fill,
        threads,
    )
}

/// Like [`warp`] with an arbitrary mapping: `source_of(x, y)` gives the source position (pixel index units, the centre
/// of the top left pixel is `(0, 0)`) for the destination pixel `(x, y)`.
pub fn warp_with(
    image: &Image,
    source_of: impl Fn(f64, f64) -> (f64, f64),
    interpolation: Interpolation,
    size: (u32, u32),
    fill: &[u16],
) -> Result<Image> {
    let source = Source::new(image, interpolation, fill);
    let out = (0..size.1).flat_map(|y| source.row(y, size.0, &source_of)).collect();
    Image::from_samples(size.0, size.1, image.bits(), image.color(), out)
}

/// [`warp_with`] with the rows spread over up to `threads` threads (0 means all CPUs, same result); `source_of` must
/// be callable from several threads.
pub fn warp_with_parallel(
    image: &Image,
    source_of: impl Fn(f64, f64) -> (f64, f64) + Sync,
    interpolation: Interpolation,
    size: (u32, u32),
    fill: &[u16],
    threads: usize,
) -> Result<Image> {
    let source = Source::new(image, interpolation, fill);
    let rows: Vec<u32> = (0..size.1).collect();
    let out = crate::threading::map_parallel(&rows, threads, |&y| source.row(y, size.0, &source_of)).concat();
    Image::from_samples(size.0, size.1, image.bits(), image.color(), out)
}

struct Source {
    samples: Vec<u16>,
    w: usize,
    h: usize,
    c: usize,
    max: f64,
    interpolation: Interpolation,
    fill: Vec<u16>,
}

impl Source {
    fn new(image: &Image, interpolation: Interpolation, fill: &[u16]) -> Self {
        let c = image.channels();
        Self {
            samples: image.samples_u16(),
            w: image.width() as usize,
            h: image.height() as usize,
            c,
            max: f64::from(image.max_value()),
            interpolation,
            fill: (0..c).map(|k| fill.get(k).copied().unwrap_or(0)).collect(),
        }
    }

    fn row(&self, y: u32, width: u32, source_of: &impl Fn(f64, f64) -> (f64, f64)) -> Vec<u16> {
        let (w, h, c, src, fill) = (self.w, self.h, self.c, &self.samples, &self.fill);
        let mut out = Vec::with_capacity(width as usize * c);
        for x in 0..width {
            let (sx, sy) = source_of(f64::from(x), f64::from(y));
            match self.interpolation {
                Interpolation::Nearest => {
                    let (ix, iy) = (sx.round(), sy.round());
                    if ix >= 0.0 && iy >= 0.0 && (ix as usize) < w && (iy as usize) < h {
                        let at = (iy as usize * w + ix as usize) * c;
                        out.extend_from_slice(&src[at..at + c]);
                    } else {
                        out.extend_from_slice(fill);
                    }
                }
                Interpolation::Bilinear => {
                    if sx < -0.5
                        || sy < -0.5
                        || sx > w as f64 - 0.5
                        || sy > h as f64 - 0.5
                        || !sx.is_finite()
                        || !sy.is_finite()
                    {
                        out.extend_from_slice(fill);
                        continue;
                    }
                    let (x0, y0) = (sx.floor(), sy.floor());
                    let (fx, fy) = (sx - x0, sy - y0);
                    let pick = |px: f64, py: f64| {
                        (
                            px.clamp(0.0, w as f64 - 1.0) as usize,
                            py.clamp(0.0, h as f64 - 1.0) as usize,
                        )
                    };
                    let (a, b, cc, d) = (
                        pick(x0, y0),
                        pick(x0 + 1.0, y0),
                        pick(x0, y0 + 1.0),
                        pick(x0 + 1.0, y0 + 1.0),
                    );
                    for k in 0..c {
                        let s = |p: (usize, usize)| f64::from(src[(p.1 * w + p.0) * c + k]);
                        let top = s(a) * (1.0 - fx) + s(b) * fx;
                        let bottom = s(cc) * (1.0 - fx) + s(d) * fx;
                        out.push((top * (1.0 - fy) + bottom * fy).round().clamp(0.0, self.max) as u16);
                    }
                }
            }
        }
        out
    }
}
