//! `feConvolveMatrix` and `feDisplacementMap`.

use super::{Area, Channel, Convolve, EdgeMode, to_pixel};

const CHANNELS: usize = 4;
const ALPHA: usize = 3;
const DEFAULT_ORDER: u32 = 3;

/// A convolution ready to run: weights already divided and rotated, the target inside the matrix.
pub(super) struct Kernel {
    size: [usize; 2],
    weights: Vec<f32>,
    target: [usize; 2],
    bias: f32,
    edge_mode: EdgeMode,
    preserve_alpha: bool,
}

impl Kernel {
    /// `None` when the primitive passes its input on (a kernel with a wrong number of values).
    pub(super) fn new(c: &Convolve) -> Option<Self> {
        let size = c.order.map(|n| if n == 0 { DEFAULT_ORDER } else { n });
        let target = [0, 1].map(|axis| match c.target[axis].and_then(|t| u32::try_from(t).ok()) {
            Some(t) if t < size[axis] => t,
            _ => size[axis] / 2,
        });
        if c.kernel.len() as u64 != u64::from(size[0]) * u64::from(size[1]) {
            return None;
        }
        let sum: f64 = c.kernel.iter().map(|w| f64::from(*w)).sum();
        let divisor = match c.divisor {
            Some(d) if d != 0.0 && d.is_finite() => f64::from(d),
            _ if sum == 0.0 => 1.0,
            _ => sum,
        };
        let [w, h] = size.map(|n| n as usize);
        let weights = (0..h)
            .flat_map(|row| (0..w).map(move |col| (row, col)))
            .map(|(row, col)| (f64::from(c.kernel[(h - 1 - row) * w + (w - 1 - col)]) / divisor) as f32)
            .collect();
        Some(Self {
            size: [w, h],
            weights,
            target: target.map(|t| t as usize),
            bias: c.bias,
            edge_mode: c.edge_mode,
            preserve_alpha: c.preserve_alpha,
        })
    }

    /// Size of the buffer that holds the area with the margins of the kernel.
    pub(super) fn padded_bytes(&self, area: Area) -> u64 {
        const PIXEL_BYTES: u64 = (CHANNELS * size_of::<f32>()) as u64;
        let [width, height] =
            [(area.width(), self.size[0]), (area.height(), self.size[1])].map(|(side, kernel)| (side + kernel) as u64);
        width.saturating_mul(height).saturating_mul(PIXEL_BYTES)
    }
}

fn extend(index: i64, len: usize, mode: EdgeMode) -> Option<usize> {
    let len = len as i64;
    if (0..len).contains(&index) {
        return Some(index as usize);
    }
    let wrapped = match mode {
        EdgeMode::Duplicate => index.clamp(0, len - 1),
        EdgeMode::Wrap => index.rem_euclid(len),
        EdgeMode::Mirror => match index.rem_euclid(2 * len) {
            r if r < len => r,
            r => 2 * len - 1 - r,
        },
        EdgeMode::None => return None,
    };
    Some(wrapped as usize)
}

/// The area as straight float pixels extended by the kernel margins, so the sums need no edge checks.
fn padded_input(src: &[u8], width: usize, area: Area, kernel: &Kernel) -> (Vec<f32>, usize) {
    let (aw, ah) = (area.width(), area.height());
    let [kw, kh] = kernel.size;
    let [tx, ty] = kernel.target;
    let pw = aw + kw - 1;
    let ph = ah + kh - 1;
    let mut input = vec![[0.0f32; CHANNELS]; aw * ah];
    for (y, row) in input.chunks_exact_mut(aw).enumerate() {
        let pixels = src[area.row(area.y0 + y, width)].as_chunks::<4>().0;
        for (o, p) in row.iter_mut().zip(pixels) {
            let a = f32::from(p[ALPHA]) / 255.0;
            *o = if kernel.preserve_alpha {
                let un = |c: u8| if a > 0.0 { f32::from(c) / 255.0 / a } else { 0.0 };
                [un(p[0]), un(p[1]), un(p[2]), a]
            } else {
                p.map(|c| f32::from(c) / 255.0)
            };
        }
    }
    let cols: Vec<Option<usize>> = (0..pw)
        .map(|px| extend(px as i64 - tx as i64, aw, kernel.edge_mode))
        .collect();
    let mut padded = vec![0.0f32; pw * ph * CHANNELS];
    for (py, out) in padded.chunks_exact_mut(pw * CHANNELS).enumerate() {
        let Some(row) = extend(py as i64 - ty as i64, ah, kernel.edge_mode) else {
            continue;
        };
        for (o, col) in out.as_chunks_mut::<CHANNELS>().0.iter_mut().zip(&cols) {
            if let Some(col) = col {
                *o = input[row * aw + col];
            }
        }
    }
    (padded, pw)
}

#[inline(always)]
fn to_byte(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

#[inline(always)]
pub(super) fn convolve(src: &[u8], dst: &mut [u8], width: usize, area: Area, kernel: &Kernel) {
    let (aw, ah) = (area.width(), area.height());
    let (padded, pw) = padded_input(src, width, area, kernel);
    let [kw, kh] = kernel.size;
    let mut sums = vec![0.0f32; aw * CHANNELS];
    for y in 0..ah {
        sums.fill(0.0);
        for j in 0..kh {
            let row = &padded[(y + j) * pw * CHANNELS..][..pw * CHANNELS];
            for i in 0..kw {
                let weight = kernel.weights[j * kw + i];
                if weight == 0.0 {
                    continue;
                }
                for (s, p) in sums.iter_mut().zip(&row[i * CHANNELS..]) {
                    *s += p * weight;
                }
            }
        }
        let out = &mut dst[((area.y0 + y) * width + area.x0) * CHANNELS..][..aw * CHANNELS];
        let alphas = &padded[(y + kernel.target[1]) * pw * CHANNELS..][kernel.target[0] * CHANNELS..];
        let pixels = out
            .as_chunks_mut::<CHANNELS>()
            .0
            .iter_mut()
            .zip(sums.as_chunks::<CHANNELS>().0);
        let bias = kernel.bias;
        if kernel.preserve_alpha {
            for (x, (o, sum)) in pixels.enumerate() {
                let a = alphas[x * CHANNELS + ALPHA];
                let channel = |c: usize| to_byte((sum[c] + bias).clamp(0.0, 1.0) * a);
                *o = [channel(0), channel(1), channel(2), to_byte(a)];
            }
        } else {
            for (o, sum) in pixels {
                let a = (sum[ALPHA] + bias).clamp(0.0, 1.0);
                let channel = |c: usize| to_byte((sum[c] + bias * a).clamp(0.0, a));
                *o = [channel(0), channel(1), channel(2), to_byte(a)];
            }
        }
    }
}

#[inline(always)]
pub(super) fn displacement(
    src: &[u8],
    map: &[u8],
    dst: &mut [u8],
    (width, height): (usize, usize),
    area: Area,
    scale: [f32; 2],
    channels: [Channel; 2],
) {
    let scale = scale.map(|s| s.clamp(-f32::MAX, f32::MAX));
    let index = |c: Channel| match c {
        Channel::Red => 0,
        Channel::Green => 1,
        Channel::Blue => 2,
        Channel::Alpha => ALPHA,
    };
    let [cx, cy] = channels.map(index);
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let m = &map[(y * width + x) * CHANNELS..][..CHANNELS];
            let a = f32::from(m[ALPHA]) / 255.0;
            let value = |c: usize| {
                if c == ALPHA {
                    a
                } else if a > 0.0 {
                    (f32::from(m[c]) / 255.0 / a).min(1.0)
                } else {
                    0.0
                }
            };
            let sx = x as i64 + to_pixel((scale[0] * (value(cx) - 0.5)).round());
            let sy = y as i64 + to_pixel((scale[1] * (value(cy) - 0.5)).round());
            if sx >= 0 && sy >= 0 && (sx as usize) < width && (sy as usize) < height {
                let from = (sy as usize * width + sx as usize) * CHANNELS;
                dst[(y * width + x) * CHANNELS..][..CHANNELS].copy_from_slice(&src[from..from + CHANNELS]);
            }
        }
    }
}
