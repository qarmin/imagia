//! Wavelet coded planes of Canon's CRX codec (compact raw, CR3 with `CMP1` wavelet levels 1 to 3). A plane is cut into
//! `1 + 3 * levels` subbands, stored one after the other in the order LL, then for the coarsest level to the finest the
//! band that is high-pass horizontally only, the one that is high-pass vertically only and the diagonal one. The plane
//! is the reversible 5/3 wavelet (lifting with `d = odd - ((even + even') >> 1)` and `s = even + ((d' + d + 2) >> 2)`,
//! the vertical pass first, the borders mirrored) of the sensor samples of one colour; the stored values of the high
//! bands are the coefficients divided by `STEPS`. The LL band is coded like a lossless plane (`crx.rs`, its values can
//! leave the range of the sensor). The other bands use the same Golomb-Rice coder with these differences, found by
//! decoding against the forward transform of LibRaw's mosaic of the EOS RP sample:
//! - a coefficient is the error itself (no prediction); the first sample after a run is never 0 (`after_run`);
//! - the run mode starts when the left, upper and upper right coefficients are all 0;
//! - `k` follows the left symbol alone (for the first sample of a row the last symbol of the row before, unchanged
//!   when that row ended in a run) and then rises by one when the `k` kept for the sample at the upper right is two or
//!   more above it (not at the first column; past the last column the reference is the first sample of the row itself,
//!   but only when the sample above is not a run position). This rise also applies to the `k` a run starts with, and
//!   the sample that ends the run keeps that `k`;
//! - what is kept as `k` of a sample for the row below: the `k` used, except for run positions (-1, only the first one
//!   keeps the `k` the run started with) and for the sample ending a run of length 1 or more (-1); a sample after a
//!   run of length 0 keeps its `k`.
//!
//! The sample plane of the EOS RP (one tile, short subband records) is identical to LibRaw's; files with several tiles
//! (the coefficient arrays of a tile hold extra columns of the neighbouring tile) or with long subband records (codec
//! version 2) are not decoded.

use super::crx::{Bits, RUN_BITS, VALUE_LIMIT, decode_signed_plane, error, next_k};

/// The sample the run ends with is never 0: `s` stands for 1, -1, 2, -2 ... counted from the other side than a normal error.
fn after_run(symbol: u32) -> i32 {
    if symbol & 1 == 1 {
        ((symbol + 1) >> 1) as i32
    } else {
        -((symbol >> 1) as i32) - 1
    }
}

/// Multiplier of the coefficients of the three high-pass bands of each level (finest first, the diagonal band last):
/// the stored values are the coefficients divided by it. Measured as the ratio of the decoded bands to the forward
/// transform of LibRaw's mosaic on the EOS RP and 90D samples (every coefficient was an exact multiple).
const STEPS: [[i32; 3]; 3] = [[12, 12, 25], [4, 4, 8], [1, 1, 1]];

/// `k` rises by one when the `k` of the sample at the upper right is two or more above it (not for the first sample of a row).
fn rise(k: u32, has_context: bool, reference: i32) -> u32 {
    if has_context && reference >= k as i32 + 2 { k + 1 } else { k }
}

/// One high-pass band; `Err` with the rows decoded so far (the rest 0) when the data ends before the band does.
fn decode_band(data: &[u8], width: usize, height: usize) -> Result<Vec<i32>, Vec<i32>> {
    let mut out = vec![0_i32; width * height];
    if width == 0 {
        return Ok(out);
    }
    let mut reader = Bits::new(data);
    let mut up = vec![0_i32; width];
    let mut row = vec![0_i32; width];
    let mut symbols = vec![0_u32; width];
    let mut up_k = vec![-1_i32; width];
    let mut row_k = vec![-1_i32; width];
    let (mut k, mut run_index, mut last) = (0_u32, 0_usize, 0_u32);
    let mut skip_row = usize::MAX;
    for y in 0..height {
        let mut x = 0;
        while x < width {
            let above = up[x];
            let left = if x > 0 { row[x - 1] } else { above };
            let above_right = if x + 1 < width { up[x + 1] } else { above };
            let predicted = if x == 0 { last } else { symbols[x - 1] };
            let mut next = if x > 0 || skip_row != y { next_k(k, predicted) } else { k };
            let reference = match x + 1 < width {
                true => up_k[x + 1],
                false if up_k[x] >= 0 => row_k[0],
                false => -1,
            };
            next = rise(next, y > 0 && x > 0, reference);
            if x + 1 < width && left == 0 && above == 0 && above_right == 0 {
                let mut n = 0;
                if reader.bit() {
                    n = 1;
                    while x + n < width {
                        let block = RUN_BITS[run_index];
                        if reader.bit() {
                            let full = x + n + (1 << block) <= width;
                            n = (n + (1 << block)).min(width - x);
                            if full {
                                run_index = (run_index + 1).min(RUN_BITS.len() - 1);
                            }
                        } else {
                            n += reader.bits(block) as usize;
                            break;
                        }
                    }
                    n = n.min(width - x);
                    if x + n < width {
                        run_index = run_index.saturating_sub(1);
                    }
                }
                row[x..x + n].fill(0);
                symbols[x..x + n].fill(0);
                row_k[x..x + n].fill(-1);
                if n > 0 {
                    row_k[x] = next as i32;
                }
                k = next;
                x += n;
                if x >= width {
                    skip_row = y + 1;
                    break;
                }
                let s = reader.rice(k);
                row[x] = after_run(s).clamp(-VALUE_LIMIT, VALUE_LIMIT);
                symbols[x] = s;
                row_k[x] = if n == 0 { k as i32 } else { -1 };
                last = s;
                x += 1;
                continue;
            }
            let s = reader.rice(next);
            row[x] = error(s).clamp(-VALUE_LIMIT, VALUE_LIMIT);
            symbols[x] = s;
            row_k[x] = next as i32;
            last = s;
            k = next;
            x += 1;
        }
        out[y * width..(y + 1) * width].copy_from_slice(&row);
        std::mem::swap(&mut up, &mut row);
        std::mem::swap(&mut up_k, &mut row_k);
        if reader.exhausted() {
            return Err(out);
        }
    }
    Ok(out)
}

/// Contribution of the neighbouring high-pass samples to an even sample, with the border samples mirrored.
fn update(high_before: i32, high: i32) -> i32 {
    (high_before + high + 2) >> 2
}

/// Inverse of the horizontal 5/3 step for one row: `out` has `low.len() + high.len()` samples.
fn synthesize_row(low: &[i32], high: &[i32], out: &mut [i32]) {
    let n = out.len();
    let at = |i: isize| -> i32 {
        let i = if i < 0 { -i - 1 } else { i } as usize;
        high.get(i.min(high.len().saturating_sub(1))).copied().unwrap_or(0)
    };
    for (i, &s) in low.iter().enumerate() {
        out[2 * i] = s - update(at(i as isize - 1), at(i as isize));
    }
    for (i, &d) in high.iter().enumerate() {
        let left = out[2 * i];
        let right = if 2 * i + 2 < n { out[2 * i + 2] } else { out[n.saturating_sub(2)] };
        out[2 * i + 1] = d + ((left + right) >> 1);
    }
}

/// One level of the inverse transform; `out` is `width * height`, the bands have the sizes the forward step gives.
fn synthesize(bands: [&[i32]; 4], width: usize, height: usize) -> Vec<i32> {
    let [ll, horizontal, vertical, diagonal] = bands;
    let (low_width, high_width) = (width.div_ceil(2), width / 2);
    let (low_height, high_height) = (height.div_ceil(2), height / 2);
    let mut low_rows = vec![0_i32; low_height * width];
    for (y, row) in low_rows.chunks_exact_mut(width.max(1)).enumerate() {
        synthesize_row(&ll[y * low_width..][..low_width], &horizontal[y * high_width..][..high_width], row);
    }
    let mut high_rows = vec![0_i32; high_height * width];
    for (y, row) in high_rows.chunks_exact_mut(width.max(1)).enumerate() {
        synthesize_row(&vertical[y * low_width..][..low_width], &diagonal[y * high_width..][..high_width], row);
    }
    let mut out = vec![0_i32; width * height];
    let high_at = |i: isize| -> &[i32] {
        let i = if i < 0 { -i - 1 } else { i } as usize;
        let i = i.min(high_height.saturating_sub(1));
        &high_rows[i * width..][..width]
    };
    for i in 0..low_height {
        let (before, here) = (high_at(i as isize - 1), high_at(i as isize));
        let target = &mut out[2 * i * width..][..width];
        let low = &low_rows[i * width..][..width];
        if high_height == 0 {
            target.copy_from_slice(low);
            continue;
        }
        for x in 0..width {
            target[x] = low[x] - update(before[x], here[x]);
        }
    }
    for i in 0..high_height {
        let (head, tail) = out.split_at_mut((2 * i + 1) * width);
        let even_before = &head[2 * i * width..];
        let (row, rest) = tail.split_at_mut(width);
        let even_after: &[i32] = if 2 * i + 2 < height { &rest[..width] } else { &even_before[..width.min(even_before.len())] };
        let high = &high_rows[i * width..][..width];
        for x in 0..width {
            row[x] = high[x] + ((even_before[x] + even_after[x]) >> 1);
        }
    }
    out
}

/// Sizes of the image at each level, level 0 first.
fn level_sizes(width: usize, height: usize, levels: usize) -> Vec<(usize, usize)> {
    let mut sizes = vec![(width, height)];
    for _ in 0..levels {
        let &(w, h) = sizes.last().unwrap_or(&(0, 0));
        sizes.push((w.div_ceil(2), h.div_ceil(2)));
    }
    sizes
}

/// Decodes one plane of `width * height` samples from its `1 + 3 * levels` subbands (`lengths` are their byte counts);
/// `Err` with the plane as far as it could be decoded when a band ends early.
pub(super) fn decode_plane_wavelet(
    data: &[u8],
    lengths: &[usize],
    width: usize,
    height: usize,
    bits: u8,
    levels: usize,
) -> Result<Vec<u16>, Vec<u16>> {
    let sizes = level_sizes(width, height, levels);
    let mut parts = Vec::with_capacity(lengths.len());
    let mut at = 0_usize;
    for &len in lengths {
        let end = at.saturating_add(len);
        parts.push(data.get(at.min(data.len())..end.min(data.len())).unwrap_or_default());
        at = end;
    }
    let mut damaged = lengths.len() != 1 + 3 * levels;
    if damaged {
        return Err(vec![0; width * height]);
    }
    let &(ll_width, ll_height) = sizes.last().unwrap_or(&(0, 0));
    let mut image = match decode_signed_plane(parts[0], ll_width, ll_height, bits) {
        Ok(plane) => plane,
        Err(plane) => {
            damaged = true;
            plane
        }
    };
    for level in (1..=levels).rev() {
        let (w, h) = sizes[level - 1];
        let (low_w, high_w, low_h, high_h) = (w.div_ceil(2), w / 2, h.div_ceil(2), h / 2);
        let first = 1 + 3 * (levels - level);
        let mut bands = Vec::with_capacity(3);
        for (index, (bw, bh)) in [(high_w, low_h), (low_w, high_h), (high_w, high_h)].into_iter().enumerate() {
            let mut band = match decode_band(parts[first + index], bw, bh) {
                Ok(band) => band,
                Err(band) => {
                    damaged = true;
                    band
                }
            };
            let step = STEPS[level - 1][index];
            band.iter_mut().for_each(|v| *v = v.saturating_mul(step));
            bands.push(band);
        }
        image = synthesize([&image, &bands[0], &bands[1], &bands[2]], w, h);
    }
    let top = (1_i32 << bits.clamp(1, 16)) - 1;
    let plane = image
        .iter()
        .map(|&v| v.clamp(0, top) as u16)
        .collect();
    if damaged { Err(plane) } else { Ok(plane) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyse_1d(x: &[i32]) -> (Vec<i32>, Vec<i32>) {
        let n = x.len();
        let at = |i: usize| x[if i >= n { 2 * (n - 1) - i } else { i }];
        let high: Vec<i32> = (0..n / 2).map(|i| x[2 * i + 1] - ((at(2 * i) + at(2 * i + 2)) >> 1)).collect();
        let d = |i: isize| high[(if i < 0 { -i - 1 } else { i } as usize).min(high.len() - 1)];
        let low = (0..n.div_ceil(2)).map(|i| x[2 * i] + update(d(i as isize - 1), d(i as isize))).collect();
        (low, high)
    }

    #[test]
    fn rows_round_trip() {
        for n in [2_usize, 4, 5, 8, 13, 16] {
            let x: Vec<i32> = (0..n as i32).map(|i| (i * 977 + 13) % 400 - 150).collect();
            let (low, high) = analyse_1d(&x);
            let mut out = vec![0; n];
            synthesize_row(&low, &high, &mut out);
            assert_eq!(out, x, "{n}");
        }
    }

    #[test]
    fn levels_round_trip() {
        let (w, h) = (16, 12);
        let image: Vec<i32> = (0..w * h).map(|i| ((i * 31 + i / w * 7) % 251) as i32).collect();
        let columns: Vec<(Vec<i32>, Vec<i32>)> =
            (0..w).map(|x| analyse_1d(&(0..h).map(|y| image[y * w + x]).collect::<Vec<_>>())).collect();
        let (lw, hw, lh, hh) = (w.div_ceil(2), w / 2, h.div_ceil(2), h / 2);
        let pass = |rows: Vec<Vec<i32>>| -> (Vec<i32>, Vec<i32>) {
            let (mut low, mut high) = (Vec::new(), Vec::new());
            for row in rows {
                let (l, hi) = analyse_1d(&row);
                low.extend(l);
                high.extend(hi);
            }
            (low, high)
        };
        let low_rows: Vec<Vec<i32>> = (0..lh).map(|y| columns.iter().map(|c| c.0[y]).collect()).collect();
        let high_rows: Vec<Vec<i32>> = (0..hh).map(|y| columns.iter().map(|c| c.1[y]).collect()).collect();
        let (ll, horizontal) = pass(low_rows);
        let (vertical, diagonal) = pass(high_rows);
        assert_eq!((ll.len(), horizontal.len(), vertical.len(), diagonal.len()), (lw * lh, hw * lh, lw * hh, hw * hh));
        assert_eq!(synthesize([&ll, &horizontal, &vertical, &diagonal], w, h), image);
    }

    #[test]
    fn runs_end_with_a_nonzero_sample() {
        assert_eq!([0, 1, 2, 3].map(after_run), [-1, 1, -2, 2]);
    }

    #[test]
    fn garbage_ends_without_panicking() {
        for len in [0, 1, 7, 64] {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let _ = decode_band(&data, 33, 9);
            let _ = decode_plane_wavelet(&data, &[3, 5, 5, 5, 9, 9, 9, 20, 20, 20], 64, 40, 14, 3);
        }
        decode_band(&[], 4, 4).unwrap_err();
    }
}
