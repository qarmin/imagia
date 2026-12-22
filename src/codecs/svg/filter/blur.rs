//! `feGaussianBlur` on premultiplied RGBA8: an exact kernel for small deviations, three box blurs (the
//! approximation of the SVG specification) for large ones.

use core::ops::Range;

use super::{Area, scratch::Scratch};

pub(super) const RGBA: usize = 4;
/// Deviations (in pixels) from which three box blurs replace the kernel.
const BOX_FROM: f32 = 2.0;
const KERNEL_SIGMAS: f32 = 3.0;
const WEIGHT_ONE: u32 = 1 << 15;
const WEIGHT_HALF: u32 = WEIGHT_ONE / 2;
const BOX_PASSES: usize = 3;

#[derive(Clone)]
enum Pass {
    Kernel(Vec<u32>),
    Box { left: usize, right: usize },
}

impl Pass {
    fn reach(&self) -> usize {
        match self {
            Self::Kernel(weights) => weights.len() - 1,
            Self::Box { left, right } => (*left).max(*right) + 1,
        }
    }
}

fn kernel(sigma: f32) -> Vec<u32> {
    let radius = (KERNEL_SIGMAS * sigma).ceil().max(1.0) as usize;
    let exact: Vec<f32> = (0..=radius)
        .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total = exact[0] + 2.0 * exact[1..].iter().sum::<f32>();
    let mut weights: Vec<u32> = exact
        .iter()
        .map(|w| (w / total * WEIGHT_ONE as f32).round() as u32)
        .collect();
    let sum = weights[0] + 2 * weights[1..].iter().sum::<u32>();
    weights[0] = (weights[0] + WEIGHT_ONE).saturating_sub(sum).min(WEIGHT_ONE - 1);
    weights
}

fn passes(sigma: f32) -> Vec<Pass> {
    if sigma.is_nan() || sigma <= 0.0 {
        return Vec::new();
    }
    if sigma < BOX_FROM {
        return vec![Pass::Kernel(kernel(sigma))];
    }
    let n = BOX_PASSES as f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor().min(1.0e7);
    if lower % 2.0 == 0.0 {
        lower -= 1.0;
    }
    let larger = ((12.0 * sigma * sigma - n * lower * lower - 4.0 * n * lower - 3.0 * n) / (-4.0 * lower - 4.0))
        .round()
        .clamp(0.0, n) as usize;
    (0..BOX_PASSES)
        .map(|i| {
            let half = ((if i < larger { lower } else { lower + 2.0 }) as usize - 1) / 2;
            Pass::Box {
                left: half,
                right: half,
            }
        })
        .collect()
}

/// Largest window whose average fits the 32-bit multiplication (vectorises); wider windows use 64 bits.
const NARROW_WINDOW: usize = 4096;
const NARROW_SHIFT: u32 = 23;
const WIDE_SHIFT: u32 = 32;

/// The average over a window of `n` samples as a multiplication and a shift.
#[derive(Clone, Copy)]
struct Average {
    narrow: bool,
    inverse: u64,
}

impl Average {
    fn new(n: usize) -> Self {
        let narrow = n <= NARROW_WINDOW;
        let shift = if narrow { NARROW_SHIFT } else { WIDE_SHIFT };
        Self {
            narrow,
            inverse: (1u64 << shift).div_ceil(n as u64),
        }
    }

    #[inline(always)]
    fn of(self, sum: u32) -> u8 {
        if self.narrow {
            ((sum * self.inverse as u32 + (1 << (NARROW_SHIFT - 1))) >> NARROW_SHIFT).min(255) as u8
        } else {
            ((u64::from(sum) * self.inverse + (1 << (WIDE_SHIFT - 1))) >> WIDE_SHIFT).min(255) as u8
        }
    }
}

fn total_reach(passes: &[Pass]) -> usize {
    passes.iter().map(Pass::reach).sum()
}

const EMPTY_BLOCK: usize = 64;

fn is_blank(block: &[u8]) -> bool {
    let (words, rest) = block.as_chunks::<8>();
    words.iter().fold(0u64, |any, c| any | u64::from_ne_bytes(*c)) == 0 && rest.iter().all(|&b| b == 0)
}

/// `area` cut down to what the opaque-or-not content of `src` can reach through blurs of the given reaches
/// (`dst` is zero outside of it).
fn reachable<const CHANNELS: usize>(src: &[u8], width: usize, height: usize, area: Area, reach: [usize; 2]) -> Area {
    let within = Area {
        x0: area.x0.saturating_sub(reach[0]),
        y0: area.y0.saturating_sub(reach[1]),
        x1: (area.x1 + reach[0]).min(width),
        y1: (area.y1 + reach[1]).min(height),
    };
    if within.is_empty() {
        return within;
    }
    let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
    for y in within.y0..within.y1 {
        let row = &src[(y * width + within.x0) * CHANNELS..(y * width + within.x1) * CHANNELS];
        let blocks = row.chunks(EMPTY_BLOCK);
        let Some(first) = blocks.clone().position(|b| !is_blank(b)) else {
            continue;
        };
        let last = blocks.rev().position(|b| !is_blank(b)).unwrap_or(0);
        let total = row.len().div_ceil(EMPTY_BLOCK);
        x0 = x0.min(within.x0 + first * EMPTY_BLOCK / CHANNELS);
        x1 = x1.max(within.x0 + ((total - last) * EMPTY_BLOCK).min(row.len()) / CHANNELS);
        y0 = y0.min(y);
        y1 = y + 1;
    }
    if y0 == usize::MAX {
        return Area {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        };
    }
    Area {
        x0: area.x0.max(x0.saturating_sub(reach[0])),
        y0: area.y0.max(y0.saturating_sub(reach[1])),
        x1: area.x1.min(x1 + reach[0]),
        y1: area.y1.min(y1 + reach[1]),
    }
}

/// Blurs `src` (`width` x `height` pixels) into `dst` inside `area`; the rest of `dst` is not touched. The work
/// buffer reaches out of the plane (by at most one plane size) because box passes spread energy over its edges.
pub(super) fn gaussian<const CHANNELS: usize>(
    src: &[u8],
    width: usize,
    height: usize,
    area: Area,
    std_dev: [f32; 2],
    dst: &mut [u8],
) {
    let [horizontal, vertical] = std_dev.map(passes);
    let area = reachable::<CHANNELS>(
        src,
        width,
        height,
        area,
        [total_reach(&horizontal), total_reach(&vertical)],
    );
    if area.is_empty() {
        return;
    }
    let span = |from: usize, to: usize, reach: usize, size: usize| {
        let low = (from as i64 - reach as i64).max(-(size as i64));
        let high = (to as i64 + reach as i64).min(2 * size as i64);
        (low, high)
    };
    let (gx0, gx1) = span(area.x0, area.x1, total_reach(&horizontal), width);
    let (gy0, gy1) = span(area.y0, area.y1, total_reach(&vertical), height);
    let (w, h) = ((gx1 - gx0) as usize, (gy1 - gy0) as usize);
    let (cx0, cx1) = (gx0.max(0) as usize, gx1.min(width as i64) as usize);
    let (cy0, cy1) = (gy0.max(0) as usize, gy1.min(height as i64) as usize);
    let columns = (area.x0 as i64 - gx0) as usize..(area.x1 as i64 - gx0) as usize;
    let rows = (area.y0 as i64 - gy0) as usize..(area.y1 as i64 - gy0) as usize;
    let place = Placement {
        x: cx0..cx1.max(cx0),
        y: cy0..cy1.max(cy0),
        offset: ((cx0 as i64 - gx0) as usize, (cy0 as i64 - gy0) as usize),
    };
    let narrow = crate::avx2::with_avx2(
        #[inline(always)]
        || {
            let mut narrow = Scratch::take(columns.len() * h * CHANNELS);
            if horizontal.is_empty() {
                for y in place.y.clone() {
                    let from = (y * width + area.x0) * CHANNELS;
                    let to = (y - cy0 + place.offset.1) * columns.len() * CHANNELS;
                    let len = columns.len() * CHANNELS;
                    narrow[to..to + len].copy_from_slice(&src[from..from + len]);
                }
            } else {
                let mut turned = Scratch::take(w * h * CHANNELS);
                transpose::<CHANNELS>(src, width, &place, &mut turned, h);
                for (i, pass) in horizontal.iter().enumerate() {
                    let wanted = grown(&columns, total_reach(&horizontal[i + 1..]), w);
                    pass_vertical::<CHANNELS>(&mut turned, h, w, pass, &wanted);
                }
                let back = Placement {
                    x: 0..h,
                    y: columns.clone(),
                    offset: (0, 0),
                };
                transpose::<CHANNELS>(&turned, h, &back, &mut narrow, columns.len());
                Scratch::give(turned);
            }
            for (i, pass) in vertical.iter().enumerate() {
                let wanted = grown(&rows, total_reach(&vertical[i + 1..]), h);
                pass_vertical::<CHANNELS>(&mut narrow, columns.len(), h, pass, &wanted);
            }
            narrow
        },
    );
    for y in area.y0..area.y1 {
        let from = (y as i64 - gy0) as usize * columns.len() * CHANNELS;
        let len = area.width() * CHANNELS;
        let to = (y * width + area.x0) * CHANNELS;
        dst[to..to + len].copy_from_slice(&narrow[from..from + len]);
    }
    Scratch::give(narrow);
}

/// `range` widened by `reach` on both sides, kept inside `0..limit`.
fn grown(range: &Range<usize>, reach: usize, limit: usize) -> Range<usize> {
    range.start.saturating_sub(reach)..(range.end + reach).min(limit)
}

const TRANSPOSE_BLOCK: usize = 16;
/// The part of a plane that is transposed and where it lands.
struct Placement {
    x: Range<usize>,
    y: Range<usize>,
    offset: (usize, usize),
}

/// Pixel transpose of `place` in the plane `src` (`src_width` pixels wide) into `dst` (`dst_width` pixels wide),
/// in blocks that stay in cache.
#[inline(always)]
fn transpose<const CHANNELS: usize>(src: &[u8], src_width: usize, place: &Placement, dst: &mut [u8], dst_width: usize) {
    let (src, dst) = (src.as_chunks::<CHANNELS>().0, dst.as_chunks_mut::<CHANNELS>().0);
    let (x_range, y_range) = (&place.x, &place.y);
    for y0 in y_range.clone().step_by(TRANSPOSE_BLOCK) {
        for x0 in x_range.clone().step_by(TRANSPOSE_BLOCK) {
            for y in y0..(y0 + TRANSPOSE_BLOCK).min(y_range.end) {
                for x in x0..(x0 + TRANSPOSE_BLOCK).min(x_range.end) {
                    let (tx, ty) = (x - x_range.start + place.offset.0, y - y_range.start + place.offset.1);
                    dst[tx * dst_width + ty] = src[y * src_width + x];
                }
            }
        }
    }
}

/// One pass over the rows of a plane; only the output rows in `wanted` are computed.
#[inline(always)]
fn pass_vertical<const CHANNELS: usize>(
    data: &mut [u8],
    width: usize,
    height: usize,
    pass: &Pass,
    wanted: &Range<usize>,
) {
    if wanted.is_empty() {
        return;
    }
    let row_len = width * CHANNELS;
    let first = wanted.start.saturating_sub(pass.reach());
    let last = (wanted.end + pass.reach()).min(height);
    let mut source = Scratch::take(0);
    source.extend_from_slice(&data[first * row_len..last * row_len]);
    let row = |y: usize| &source[(y - first) * row_len..(y - first + 1) * row_len];
    let mut acc = vec![0u32; row_len];
    match pass {
        Pass::Kernel(weights) => {
            for y in wanted.clone() {
                for (a, p) in acc.iter_mut().zip(row(y)) {
                    *a = weights[0] * u32::from(*p);
                }
                for (k, weight) in weights.iter().enumerate().skip(1) {
                    if y + k < height {
                        for (a, p) in acc.iter_mut().zip(row(y + k)) {
                            *a += weight * u32::from(*p);
                        }
                    }
                    if y >= k {
                        for (a, p) in acc.iter_mut().zip(row(y - k)) {
                            *a += weight * u32::from(*p);
                        }
                    }
                }
                for (o, a) in data[y * row_len..(y + 1) * row_len].iter_mut().zip(&acc) {
                    *o = ((a + WEIGHT_HALF) >> 15) as u8;
                }
            }
        }
        Pass::Box { left, right } => {
            let average = Average::new(left + right + 1);
            for y in wanted.start.saturating_sub(*left)..(wanted.start + right + 1).min(height) {
                for (a, p) in acc.iter_mut().zip(row(y)) {
                    *a += u32::from(*p);
                }
            }
            for y in wanted.clone() {
                for (o, a) in data[y * row_len..(y + 1) * row_len].iter_mut().zip(&acc) {
                    *o = average.of(*a);
                }
                let entering = y + right + 1;
                if entering < height {
                    for (a, p) in acc.iter_mut().zip(row(entering)) {
                        *a += u32::from(*p);
                    }
                }
                if y >= *left {
                    for (a, p) in acc.iter_mut().zip(row(y - left)) {
                        *a -= u32::from(*p);
                    }
                }
            }
        }
    }
    Scratch::give(source);
}
