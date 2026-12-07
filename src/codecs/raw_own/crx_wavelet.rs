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
//!   but when that first sample is a run position it only counts if the sample above is not a run position). This
//!   rise also applies to the `k` a run starts with, and the sample that ends the run keeps that `k`;
//! - what is kept as `k` of a sample for the row below: the `k` used, except for run positions (-1, only the first one
//!   keeps the `k` the run started with) and for the sample ending a run of length 1 or more (-1); a sample after a
//!   run of length 0 keeps its `k`.
//!
//! Tiles: the coefficient arrays of a tile hold the coefficients of its neighbours that the inverse transform needs at
//! the shared border (found on the G7X III, whose left tile has 705, 353 and 177 columns of every band at the three
//! levels for 704, 352 and 176 real ones, while the right tile has the real number of low columns and one more high
//! column that comes before its first sample); the widths are searched around the real ones (the data of a band is
//! used up only with the right width) and `synthesize_row` mirrors only at the borders of the image. The rows are not
//! tiled in the samples seen. Mosaics are identical to LibRaw's on the EOS RP, M200, R100, M50, R, G5X II, G7X III,
//! SX70 and 250D; the 90D, M6 Mark II and Rebel SL3 fail in one or two bands, and files with long subband records
//! (16 bytes) are not decoded.

use super::crx::{Bits, END_SLACK_BITS, RUN_BITS, VALUE_LIMIT, decode_signed_plane_measured, error, next_k};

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
#[cfg(test)]
fn decode_band(data: &[u8], width: usize, height: usize) -> Result<Vec<i32>, Vec<i32>> {
    decode_band_measured(data, width, height).0
}

/// Also returns the number of bits read, to tell a band of the right width from one decoded with a wrong width.
fn decode_band_measured(data: &[u8], width: usize, height: usize) -> (Result<Vec<i32>, Vec<i32>>, usize) {
    let mut out = vec![0_i32; width * height];
    if width == 0 {
        return (Ok(out), 0);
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
        let mut run_at_start = false;
        while x < width {
            let above = up[x];
            let left = if x > 0 { row[x - 1] } else { above };
            let above_right = if x + 1 < width { up[x + 1] } else { above };
            let predicted = if x == 0 { last } else { symbols[x - 1] };
            let mut next = if x > 0 || skip_row != y { next_k(k, predicted) } else { k };
            let reference = match x + 1 < width {
                true => up_k[x + 1],
                false if up_k[x] >= 0 || !run_at_start => row_k[0],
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
                    run_at_start |= x == 0;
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
        if y + 1 < height && reader.exhausted() {
            return (Err(out), reader.consumed_bits());
        }
    }
    let used = reader.consumed_bits();
    (if used > data.len() * 8 + END_SLACK_BITS { Err(out) } else { Ok(out) }, used)
}

/// Contribution of the neighbouring high-pass samples to an even sample, with the border samples mirrored.
fn update(high_before: i32, high: i32) -> i32 {
    (high_before + high + 2) >> 2
}

/// Inverse of the horizontal 5/3 step for one row of `out.len()` samples. `high` starts `high_before` coefficients
/// before the first odd sample (the extra coefficient a tile has of its left neighbour); coefficients and samples
/// beyond the ends are mirrored.
fn synthesize_row(low: &[i32], high: &[i32], high_before: usize, out: &mut [i32]) {
    let high_at = |k: isize| -> i32 {
        let i = k + high_before as isize;
        let i = if i < 0 { -i - 1 } else { i } as usize;
        high.get(i.min(high.len().saturating_sub(1))).copied().unwrap_or(0)
    };
    let evens: Vec<i32> = low.iter().enumerate().map(|(i, &s)| s - update(high_at(i as isize - 1), high_at(i as isize))).collect();
    let last = evens.len().saturating_sub(1);
    for (position, sample) in out.iter_mut().enumerate() {
        let k = position / 2;
        *sample = if position % 2 == 0 {
            evens.get(k).copied().unwrap_or(0)
        } else {
            high_at(k as isize) + ((evens[k.min(last)] + evens[(k + 1).min(last)]) >> 1)
        };
    }
}

/// Column counts of the bands of one level: the low bands (LL and the vertical high band) and the horizontal high
/// bands have `low` and `high` columns; `high_before` is the number of high columns before the first sample.
#[derive(Clone, Copy)]
struct Columns {
    low: usize,
    high: usize,
    high_before: usize,
}

/// One level of the inverse transform; `out` is `width * height`, the bands have the sizes the forward step gives.
fn synthesize(bands: [&[i32]; 4], width: usize, height: usize, columns: Columns) -> Vec<i32> {
    let [ll, horizontal, vertical, diagonal] = bands;
    let Columns { low: low_width, high: high_width, high_before } = columns;
    let (low_height, high_height) = (height.div_ceil(2), height / 2);
    let mut low_rows = vec![0_i32; low_height * width];
    for (y, row) in low_rows.chunks_exact_mut(width.max(1)).enumerate() {
        synthesize_row(&ll[y * low_width..][..low_width], &horizontal[y * high_width..][..high_width], high_before, row);
    }
    let mut high_rows = vec![0_i32; high_height * width];
    for (y, row) in high_rows.chunks_exact_mut(width.max(1)).enumerate() {
        synthesize_row(&vertical[y * low_width..][..low_width], &diagonal[y * high_width..][..high_width], high_before, row);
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

/// Where a plane's tile sits in the image: the coefficient arrays of a tile that has neighbours hold extra columns
/// of them, so the band widths are searched in a small range around the real ones instead of computed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tile {
    Alone,
    Tiled { left_neighbour: bool },
}

/// The band of the width (among `widths`) after which the data is used up best.
fn best_band(data: &[u8], widths: std::ops::Range<usize>, height: usize) -> (usize, Vec<i32>, bool) {
    let total = data.len() * 8;
    let mut best = None::<(usize, usize, Vec<i32>, bool)>;
    for width in widths {
        let (band, used) = decode_band_measured(data, width, height);
        let damaged = band.is_err();
        let distance = used.abs_diff(total) + if damaged { total } else { 0 };
        if best.as_ref().is_none_or(|b| distance < b.0) {
            best = Some((distance, width, band.unwrap_or_else(|rows| rows), damaged));
        }
    }
    best.map_or((0, Vec::new(), true), |(_, width, band, damaged)| (width, band, damaged))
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
    tile: Tile,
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
    let spread = if tile == Tile::Alone { 1 } else { 3 };
    let high_before = usize::from(tile == Tile::Tiled { left_neighbour: true });
    let &(ll_width, ll_height) = sizes.last().unwrap_or(&(0, 0));
    let mut ll = None::<(usize, Vec<i32>, bool)>;
    let mut best_distance = usize::MAX;
    for candidate in ll_width..ll_width + spread {
        let (plane, used) = decode_signed_plane_measured(parts[0], candidate, ll_height, bits);
        let distance = used.abs_diff(parts[0].len() * 8) + if plane.is_err() { parts[0].len() * 8 } else { 0 };
        if distance < best_distance {
            best_distance = distance;
            let bad = plane.is_err();
            ll = Some((candidate, plane.unwrap_or_else(|rows| rows), bad));
        }
    }
    let (ll_columns, mut image, ll_bad) = ll.unwrap_or_default();
    damaged |= ll_bad;
    let mut geometry = Vec::with_capacity(levels);
    let mut level_bands = Vec::with_capacity(levels);
    for level in 1..=levels {
        let (w, h) = sizes[level - 1];
        let (low_h, high_h) = (h.div_ceil(2), h / 2);
        let first = 1 + 3 * (levels - level);
        let (high_w, horizontal, bad) = best_band(parts[first], w / 2..w / 2 + spread, low_h);
        damaged |= bad;
            let (low_w, vertical, bad) = if level == levels && spread == 1 {
            let (band, used) = decode_band_measured(parts[first + 1], ll_columns, high_h);
            (ll_columns, band.unwrap_or_else(|rows| rows), used > parts[first + 1].len() * 8 + 64)
        } else {
            best_band(parts[first + 1], w.div_ceil(2)..w.div_ceil(2) + spread, high_h)
        };
        damaged |= bad;
            let (band, used) = decode_band_measured(parts[first + 2], high_w, high_h);
        damaged |= band.is_err() || used > parts[first + 2].len() * 8 + 64;
            let mut bands = [horizontal, vertical, band.unwrap_or_else(|rows| rows)];
        for (band, step) in bands.iter_mut().zip(STEPS[level - 1]) {
            for v in band.iter_mut() {
                *v = v.saturating_mul(step);
            }
        }
        geometry.push(Columns { low: low_w, high: high_w, high_before });
        level_bands.push(bands);
    }
    for level in (1..=levels).rev() {
        let columns = geometry[level - 1];
        if image.len() != columns.low * sizes[level].1 {
            return Err(vec![0; width * height]);
        }
        let target = if level == 1 { width } else { geometry[level - 2].low };
        let bands = &level_bands[level - 1];
        image = synthesize([&image, &bands[0], &bands[1], &bands[2]], target, sizes[level - 1].1, columns);
    }
    let top = (1_i32 << bits.clamp(1, 16)) - 1;
    let plane = image.iter().map(|&v| v.clamp(0, top) as u16).collect();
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
            synthesize_row(&low, &high, 0, &mut out);
            assert_eq!(out, x, "{n}");
        }
    }

    #[test]
    fn tiles_restore_their_columns_from_the_coefficients_of_the_neighbours() {
        let x: Vec<i32> = (0..40_i32).map(|i| (i * 977 + 13) % 400 - 150).collect();
        let (low, high) = analyse_1d(&x);
        let mut left = vec![0; 16];
        synthesize_row(&low[..9], &high[..9], 0, &mut left);
        assert_eq!(left, x[..16]);
        let mut right = vec![0; 24];
        synthesize_row(&low[8..], &high[7..], 1, &mut right);
        assert_eq!(right, x[16..]);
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
        assert_eq!(synthesize([&ll, &horizontal, &vertical, &diagonal], w, h, Columns { low: lw, high: hw, high_before: 0 }), image);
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
            let _ = decode_plane_wavelet(&data, &[3, 5, 5, 5, 9, 9, 9, 20, 20, 20], 64, 40, 14, 3, Tile::Alone);
            let _ = decode_plane_wavelet(&data, &[3, 5, 5, 5, 9, 9, 9, 20, 20, 20], 64, 40, 14, 3, Tile::Tiled { left_neighbour: true });
        }
        decode_band(&[], 4, 4).unwrap_err();
    }
}
