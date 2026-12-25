//! Motion compensation (H.265 §8.5.3.3): fractional sample interpolation and weighted prediction.

use crate::{
    codecs::heif::hevc::{
        motion::{InterSlice, Motion, Mv},
        recon::Frame,
        slice::Weight,
    },
    prelude::*,
};

/// Largest prediction block side.
const MAX_SIDE: usize = 64;
/// Bits of the samples between interpolation and weighting.
const INTERMEDIATE_BITS: u32 = 14;
/// Taken off these samples while they are stored: filtered in both directions they reach 33150, more than 16 bits hold.
const INTERMEDIATE_BIAS: i32 = 1 << (INTERMEDIATE_BITS - 1);

/// Luma filters by quarter sample position (Table 8-11).
const LUMA: [[i16; 8]; 4] = [
    [0, 0, 0, 64, 0, 0, 0, 0],
    [-1, 4, -10, 58, 17, -5, 1, 0],
    [-1, 4, -11, 40, 40, -11, 4, -1],
    [0, 1, -5, 17, 58, -10, 4, -1],
];

/// Chroma filters by eighth sample position (Table 8-12).
const CHROMA: [[i16; 4]; 8] = [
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
    /// Without `INTERMEDIATE_BIAS`.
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
    area: (u32, u32, u32, u32),
    layout: (usize, u32, u32),
    scratch: &mut Scratch,
) {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 support was checked just above.
        unsafe { predict_avx2(frame, slice, motion, area, layout, scratch) };
        return;
    }
    predict_body(frame, slice, motion, area, layout, scratch);
}

/// The same code compiled with AVX2 enabled so the sample loops use 256-bit registers.
///
/// # Safety
///
/// The CPU must support AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn predict_avx2(
    frame: &mut Frame,
    slice: &InterSlice,
    motion: &Motion,
    area: (u32, u32, u32, u32),
    layout: (usize, u32, u32),
    scratch: &mut Scratch,
) {
    predict_body(frame, slice, motion, area, layout, scratch);
}

#[inline(always)]
fn predict_body(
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

#[inline(always)]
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

/// Filters the block of `area`'s size at `at` in plane `c` into `out` (rows of `area.w` samples, 14 bits without `INTERMEDIATE_BIAS`).
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn filter_block<const N: usize>(
    source: &Frame,
    c: usize,
    area: Area,
    at: (i32, i32),
    (horizontal, vertical): (&[i16; N], &[i16; N]),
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

    let whole = |filter: &[i16; N]| filter[before] == 64;
    let first_shift = bit_depth - 8;
    let out = &mut out[..w * h];
    let from = |row: usize, column: usize, tap_step: usize| Lines {
        samples: &src[row * stride + column..],
        stride,
        tap_step,
    };
    match (whole(horizontal), whole(vertical)) {
        (true, true) => {
            let shift = INTERMEDIATE_BITS - bit_depth;
            for (row, line) in out.chunks_exact_mut(w).enumerate() {
                let from = &src[(row + before) * stride + before..][..w];
                for (o, &v) in line.iter_mut().zip(from) {
                    *o = ((i32::from(v) << shift) - INTERMEDIATE_BIAS) as i16;
                }
            }
        }
        (false, true) => filter_lines(out, w, horizontal, from(before, 0, 1), first_shift, INTERMEDIATE_BIAS),
        (true, false) => filter_lines(
            out,
            w,
            vertical,
            from(0, before, stride),
            first_shift,
            INTERMEDIATE_BIAS,
        ),
        (false, false) => {
            filter_lines(&mut rows[..w * need_h], w, horizontal, from(0, 0, 1), first_shift, 0);
            let rows = Lines {
                samples: rows,
                stride: w,
                tap_step: w,
            };
            filter_lines(out, w, vertical, rows, 6, INTERMEDIATE_BIAS);
        }
    }
}

/// A 16-bit input of the filters whose value fits into an `i16`.
pub(super) trait Sample: Copy {
    fn signed(self) -> i16;
}

/// A sum of the first filter.
impl Sample for i16 {
    #[inline(always)]
    fn signed(self) -> i16 {
        self
    }
}

/// A picture sample, of at most 12 bits in pictures with inter prediction.
impl Sample for u16 {
    #[inline(always)]
    fn signed(self) -> i16 {
        self as i16
    }
}

/// Where a filter reads: the sample of a tap for a column of a row is `samples[row * stride + tap * tap_step + column]`.
#[derive(Clone, Copy)]
pub(super) struct Lines<'a, T> {
    pub samples: &'a [T],
    pub stride: usize,
    pub tap_step: usize,
}

/// Fills the `width` wide lines of `out` with `(sum(filter[tap] * sample) >> shift) - bias`.
fn filter_lines<T: Sample, const N: usize>(
    out: &mut [i16],
    width: usize,
    filter: &[i16; N],
    lines: Lines<T>,
    shift: u32,
    bias: i32,
) {
    #[cfg(target_arch = "x86_64")]
    let done = if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 support was checked just above.
        unsafe { super::inter_avx2::filter_columns(out, width, filter, lines, shift, bias) }
    } else {
        0
    };
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    if done < width {
        filter_columns_from(done, out, width, filter, lines, shift, bias);
    }
}

fn filter_columns_from<T: Sample, const N: usize>(
    first: usize,
    out: &mut [i16],
    width: usize,
    filter: &[i16; N],
    lines: Lines<T>,
    shift: u32,
    bias: i32,
) {
    for (row, line) in out.chunks_exact_mut(width).enumerate() {
        let line = &mut line[first..];
        let mut sums = [0i32; MAX_SIDE];
        let sums = &mut sums[..line.len()];
        for (tap, &factor) in filter.iter().enumerate().filter(|(_, factor)| **factor != 0) {
            let samples = &lines.samples[row * lines.stride + tap * lines.tap_step + first..][..line.len()];
            for (sum, &v) in sums.iter_mut().zip(samples) {
                *sum += i32::from(factor) * i32::from(v.signed());
            }
        }
        for (o, &sum) in line.iter_mut().zip(&*sums) {
            *o = ((sum >> shift) - bias) as i16;
        }
    }
}

#[inline(always)]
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
            *o = ((((i32::from(p) + INTERMEDIATE_BIAS) * factor + round) >> shift) + offset).clamp(0, max) as u16;
        }
    }
}

#[inline(always)]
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
    let round = round + INTERMEDIATE_BIAS * (factors.0 + factors.1);
    let lines = first.chunks_exact(area.w).zip(second.chunks_exact(area.w));
    for (row, (a, b)) in lines.take(area.h).enumerate() {
        let out = &mut plane[(area.y + row) * stride + area.x..][..area.w];
        for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
            let sum = i32::from(a) * factors.0 + i32::from(b) * factors.1 + round;
            *o = (sum >> shift).clamp(0, max) as u16;
        }
    }
}

/// Filters a block whose size, depth, filter and samples come from `data`, and compares the AVX2 code with the plain one.
#[cfg(all(target_arch = "x86_64", any(test, feature = "fuzzing")))]
pub(crate) fn check_against_plain_code(data: &[u8]) {
    fn check<T: Sample, const N: usize>(
        (width, height): (usize, usize),
        (spare, down): (usize, bool),
        filter: &[i16; N],
        (shift, bias): (u32, i32),
        mut sample: impl FnMut() -> T,
    ) {
        let stride = width + N - 1 + spare;
        let tap_step = if down { stride } else { 1 };
        // not one sample more than the filter needs, for the address sanitizer
        let samples: Vec<T> = (0..(height - 1) * stride + (N - 1) * tap_step + width)
            .map(|_| sample())
            .collect();
        let lines = Lines {
            samples: &samples,
            stride,
            tap_step,
        };
        let (mut fast, mut plain) = (vec![0; width * height], vec![0; width * height]);
        filter_lines(&mut fast, width, filter, lines, shift, bias);
        filter_columns_from(0, &mut plain, width, filter, lines, shift, bias);
        assert_eq!(
            fast, plain,
            "{width}x{height}, step {tap_step}, shift {shift}, filter {filter:?}"
        );
    }

    let mut bytes = data.iter().copied();
    let mut next = || bytes.next().map_or(0, usize::from);
    let size = (next() % MAX_SIDE + 1, next() % MAX_SIDE + 1);
    let layout = (next() % 9, next() % 2 == 1);
    let depth = [8, 10, 12][next() % 3];
    let (luma, chroma) = (&LUMA[next() % LUMA.len()], &CHROMA[next() % CHROMA.len()]);
    let kind = next() % 4;
    let extremes = next() % 2 == 1;
    let tail: Vec<usize> = data.iter().skip(8).map(|&b| usize::from(b)).chain([0]).collect();
    let mut at = 0usize;
    let mut random = move || {
        at += 1;
        let value = tail[at % tail.len()] << 8 | tail[(at * 7 + at / tail.len()) % tail.len()];
        if !extremes {
            value
        } else if value & 256 == 0 {
            0
        } else {
            usize::MAX
        }
    };
    let max = (1usize << depth) - 1;
    let mut coded = || (random() & max) as u16;
    // what the first filter gives: up to 88 times the largest sample, down to -24 times
    let once_filtered = |v: u16| ((i32::from(v) * 112 - 24 * max as i32) >> (depth - 8)) as i16;
    match kind {
        0 => check(size, layout, luma, (depth - 8, INTERMEDIATE_BIAS), coded),
        1 => check(size, layout, chroma, (depth - 8, INTERMEDIATE_BIAS), coded),
        2 => check(size, layout, luma, (6, INTERMEDIATE_BIAS), || once_filtered(coded())),
        _ => check(size, layout, chroma, (6, INTERMEDIATE_BIAS), || once_filtered(coded())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The samples a filter multiplies with factors of one sign are 255, so the sum before the last shift passes 16 bits.
    #[test]
    fn the_largest_sum_of_both_filters_is_white() {
        let half = &LUMA[2];
        let plane: Vec<i16> = (0..64)
            .map(|i| if half[i / 8] * half[i % 8] > 0 { 255 } else { 0 })
            .collect();
        for side in [1, 4] {
            let mut picture = vec![0; 16 * 16];
            for (i, &v) in plane.iter().enumerate() {
                picture[i / 8 * 16 + i % 8] = v;
            }
            let mut rows = vec![0; side * 8];
            let mut out = vec![0; side];
            let from_picture = Lines {
                samples: &picture,
                stride: 16,
                tap_step: 1,
            };
            filter_lines(&mut rows, side, half, from_picture, 0, 0);
            let from_rows = Lines {
                samples: &rows,
                stride: side,
                tap_step: side,
            };
            filter_lines(&mut out, side, half, from_rows, 6, INTERMEDIATE_BIAS);
            assert_eq!(i32::from(out[0]) + INTERMEDIATE_BIAS, 255 * (88 * 88 + 24 * 24) / 64);
            let area = Area {
                x: 0,
                y: 0,
                w: side,
                h: 1,
            };
            let mut shown = vec![0; side];
            write_uni(&mut shown, side, area, &out, None, 0, 8);
            assert_eq!(shown[0], 255);
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_filters_like_the_plain_code() {
        let mut state = 5u32;
        for _ in 0..3000 {
            let bytes: Vec<u8> = (0..60)
                .map(|_| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (state >> 20) as u8
                })
                .collect();
            check_against_plain_code(&bytes);
        }
    }
}
