//! Motion compensation (H.265 §8.5.3.3): fractional sample interpolation and weighted prediction.

use crate::codecs::heif::hevc::{
    motion::{InterSlice, Motion, Mv},
    recon::Frame,
    slice::Weight,
};

/// Largest prediction block side.
const MAX_SIDE: usize = 64;
/// Bits of the samples between interpolation and weighting.
const INTERMEDIATE_BITS: u32 = 14;

/// Luma filters by quarter sample position (Table 8-11).
const LUMA: [[i32; 8]; 4] = [
    [0, 0, 0, 64, 0, 0, 0, 0],
    [-1, 4, -10, 58, 17, -5, 1, 0],
    [-1, 4, -11, 40, 40, -11, 4, -1],
    [0, 1, -5, 17, 58, -10, 4, -1],
];

/// Chroma filters by eighth sample position (Table 8-12).
const CHROMA: [[i32; 4]; 8] = [
    [0, 64, 0, 0],
    [-2, 58, 10, -2],
    [-4, 54, 16, -2],
    [-6, 46, 28, -4],
    [-4, 36, 36, -4],
    [-4, 28, 46, -6],
    [-2, 16, 54, -4],
    [-2, 10, 58, -2],
];

/// Buffers reused by the blocks of a picture.
#[derive(Debug)]
pub struct Scratch {
    /// Reference samples of a block that reaches outside of the picture.
    padded: Vec<u16>,
    /// Rows filtered horizontally, before the vertical filter.
    rows: Vec<i16>,
    predictions: [Vec<i16>; 2],
}

impl Default for Scratch {
    fn default() -> Self {
        const TAPS: usize = 8;
        let samples = MAX_SIDE * MAX_SIDE;
        Self {
            padded: vec![0; (MAX_SIDE + TAPS) * (MAX_SIDE + TAPS)],
            rows: vec![0; MAX_SIDE * (MAX_SIDE + TAPS)],
            predictions: [vec![0; samples], vec![0; samples]],
        }
    }
}

/// Area of one plane, in its samples.
#[derive(Debug, Clone, Copy)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// Predicts the luma area (`x`, `y`, `w`, `h`) of the first `planes` planes of `frame` from the pictures `motion` refers to.
pub fn predict(
    frame: &mut Frame,
    slice: &InterSlice,
    motion: &Motion,
    (x, y, w, h): (u32, u32, u32, u32),
    (planes, sub_w, sub_h): (usize, u32, u32),
    scratch: &mut Scratch,
) {
    for c in 0..planes {
        let (sw, sh) = if c == 0 { (1, 1) } else { (sub_w, sub_h) };
        let area = Area {
            x: (x / sw) as usize,
            y: (y / sh) as usize,
            w: (w / sw) as usize,
            h: (h / sh) as usize,
        };
        let bit_depth = u32::from(frame.bit_depth[usize::from(c > 0)]);
        for list in (0..2).filter(|&list| motion.uses(list)) {
            let source = &slice.lists[list][motion.ref_idx[list] as usize].picture.frame;
            interpolate(source, c, area, motion.mv[list], (sw, sh), bit_depth, scratch, list);
        }
        let weight = |list: usize| {
            let index = usize::try_from(motion.ref_idx[list]).ok()?;
            Some(slice.weights.as_ref()?.lists[list].get(index)?[c])
        };
        let denominator = slice
            .weights
            .as_ref()
            .map_or(0, |w| w.log2_denominator[usize::from(c > 0)]);
        let explicit = (weight(0), weight(1));
        let stride = frame.widths[c] as usize;
        let out = &mut frame.planes[c];
        let [first, second] = &scratch.predictions;
        match (motion.uses(0), motion.uses(1)) {
            (true, true) => write_bi(out, stride, area, (first, second), explicit, denominator, bit_depth),
            (true, false) => write_uni(out, stride, area, first, explicit.0, denominator, bit_depth),
            (false, _) => write_uni(out, stride, area, second, explicit.1, denominator, bit_depth),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn interpolate(
    source: &Frame,
    c: usize,
    area: Area,
    mv: Mv,
    (sw, sh): (u32, u32),
    bit_depth: u32,
    scratch: &mut Scratch,
    list: usize,
) {
    let (mx, my) = (i32::from(mv.x), i32::from(mv.y));
    let Scratch {
        padded,
        rows,
        predictions,
    } = scratch;
    let out = &mut predictions[list];
    if c == 0 {
        let at = (area.x as i32 + (mx >> 2), area.y as i32 + (my >> 2));
        let filters = (&LUMA[(mx & 3) as usize], &LUMA[(my & 3) as usize]);
        filter_block(source, c, area, at, filters, bit_depth, padded, rows, out);
    } else {
        // Vectors count quarters of a luma sample: eighths of a subsampled chroma sample, quarters otherwise.
        let split = |v: i32, sub: u32| {
            if sub == 2 {
                (v >> 3, (v & 7) as usize)
            } else {
                (v >> 2, (2 * (v & 3)) as usize)
            }
        };
        let ((ix, fx), (iy, fy)) = (split(mx, sw), split(my, sh));
        let at = (area.x as i32 + ix, area.y as i32 + iy);
        let filters = (&CHROMA[fx], &CHROMA[fy]);
        filter_block(source, c, area, at, filters, bit_depth, padded, rows, out);
    }
}

/// Filters the block of `area`'s size at `at` in plane `c` into `out` (rows of `area.w` samples, 14 bits).
#[allow(clippy::too_many_arguments)]
fn filter_block<const N: usize>(
    source: &Frame,
    c: usize,
    area: Area,
    at: (i32, i32),
    (horizontal, vertical): (&[i32; N], &[i32; N]),
    bit_depth: u32,
    padded: &mut [u16],
    rows: &mut [i16],
    out: &mut [i16],
) {
    let before = N / 2 - 1;
    let Area { w, h, .. } = area;
    let (width, height) = (source.widths[c] as usize, source.heights[c] as usize);
    let plane = &source.planes[c];
    let (x0, y0) = (at.0 - before as i32, at.1 - before as i32);
    let (need_w, need_h) = (w + N - 1, h + N - 1);
    let inside = x0 >= 0 && y0 >= 0 && x0 as usize + need_w <= width && y0 as usize + need_h <= height;
    let (src, stride) = if inside {
        (&plane[y0 as usize * width + x0 as usize..], width)
    } else {
        for (row, line) in padded.chunks_exact_mut(need_w).take(need_h).enumerate() {
            let y = (y0 + row as i32).clamp(0, height as i32 - 1) as usize;
            let from = &plane[y * width..(y + 1) * width];
            for (column, o) in line.iter_mut().enumerate() {
                *o = from[(x0 + column as i32).clamp(0, width as i32 - 1) as usize];
            }
        }
        (&*padded, need_w)
    };

    let whole = |filter: &[i32; N]| filter[before] == 64;
    let first_shift = bit_depth - 8;
    match (whole(horizontal), whole(vertical)) {
        (true, true) => {
            let shift = INTERMEDIATE_BITS - bit_depth;
            for (row, line) in out.chunks_exact_mut(w).take(h).enumerate() {
                let from = &src[(row + before) * stride + before..][..w];
                for (o, &v) in line.iter_mut().zip(from) {
                    *o = (v << shift) as i16;
                }
            }
        }
        (false, true) => {
            for (row, line) in out.chunks_exact_mut(w).take(h).enumerate() {
                let from = &src[(row + before) * stride..][..need_w];
                filter_line(line, horizontal, first_shift, |tap| &from[tap..tap + w]);
            }
        }
        (true, false) => {
            for (row, line) in out.chunks_exact_mut(w).take(h).enumerate() {
                filter_line(line, vertical, first_shift, |tap| {
                    &src[(row + tap) * stride + before..][..w]
                });
            }
        }
        (false, false) => {
            for (row, line) in rows.chunks_exact_mut(w).take(need_h).enumerate() {
                let from = &src[row * stride..][..need_w];
                filter_line(line, horizontal, first_shift, |tap| &from[tap..tap + w]);
            }
            for (row, line) in out.chunks_exact_mut(w).take(h).enumerate() {
                filter_line(line, vertical, 6, |tap| &rows[(row + tap) * w..][..w]);
            }
        }
    }
}

/// `line[i] = sum(filter[tap] * samples(tap)[i]) >> shift`.
#[inline(always)]
fn filter_line<'s, T: Copy + Into<i32> + 's, const N: usize>(
    line: &mut [i16],
    filter: &[i32; N],
    shift: u32,
    samples: impl Fn(usize) -> &'s [T],
) {
    let mut sums = [0i32; MAX_SIDE];
    let sums = &mut sums[..line.len()];
    for (tap, &factor) in filter.iter().enumerate() {
        if factor != 0 {
            for (sum, &v) in sums.iter_mut().zip(samples(tap)) {
                *sum += factor * v.into();
            }
        }
    }
    for (o, &sum) in line.iter_mut().zip(&*sums) {
        *o = (sum >> shift) as i16;
    }
}

fn write_uni(
    plane: &mut [u16],
    stride: usize,
    area: Area,
    prediction: &[i16],
    weight: Option<Weight>,
    log2_denominator: u8,
    bit_depth: u32,
) {
    let max = (1i32 << bit_depth) - 1;
    let shift = INTERMEDIATE_BITS - bit_depth;
    let (factor, offset, shift) = match weight {
        Some(w) => (w.factor, w.offset, shift + u32::from(log2_denominator)),
        None => (1, 0, shift),
    };
    let round = (1i32 << shift) >> 1;
    for (row, line) in prediction.chunks_exact(area.w).take(area.h).enumerate() {
        let out = &mut plane[(area.y + row) * stride + area.x..][..area.w];
        for (o, &p) in out.iter_mut().zip(line) {
            *o = (((i32::from(p) * factor + round) >> shift) + offset).clamp(0, max) as u16;
        }
    }
}

fn write_bi(
    plane: &mut [u16],
    stride: usize,
    area: Area,
    (first, second): (&[i16], &[i16]),
    weights: (Option<Weight>, Option<Weight>),
    log2_denominator: u8,
    bit_depth: u32,
) {
    let max = (1i32 << bit_depth) - 1;
    let shift = INTERMEDIATE_BITS - bit_depth;
    let (factors, round, shift) = match weights {
        (Some(a), Some(b)) => {
            let shift = shift + u32::from(log2_denominator);
            ((a.factor, b.factor), (a.offset + b.offset + 1) << shift, shift + 1)
        }
        _ => ((1, 1), 1 << shift, shift + 1),
    };
    let lines = first.chunks_exact(area.w).zip(second.chunks_exact(area.w));
    for (row, (a, b)) in lines.take(area.h).enumerate() {
        let out = &mut plane[(area.y + row) * stride + area.x..][..area.w];
        for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
            let sum = i32::from(a) * factors.0 + i32::from(b) * factors.1 + round;
            *o = (sum >> shift).clamp(0, max) as u16;
        }
    }
}
