//! Wavelet planes of Canon's CRX codec (CR3 compact raw, `CMP1` wavelet levels 1 to 3), after Canon's patent
//! US 2016/0323602 (second and third embodiments) and the sample files, checked against `LibRaw`'s mosaic:
//!
//! - A plane of a tile is split by the reversible 5/3 lifting wavelet (ITU-T T.800 Annex F, symmetric extension at
//!   the tile edges) into `LL` of the coarsest level and `HL`, `LH`, `HH` per level, coarsest first; each subband is
//!   a separate stream. Synthesis runs horizontally on each subband row, then vertically.
//! - `LL` is coded like a lossless plane (`crx.rs`) starting from 0. The other subbands have no prediction: run mode
//!   when the left, upper and upper right coefficients are all 0 (never at the last column), the coefficient ending a
//!   run is coded without the value 0 (symbol `s` stands for the error of `s + 1`); `k` follows the last symbol (the
//!   lossless rule, at most 15) and grows by one when the `k` stored for the next column of the row above is more
//!   than one larger (run samples store 0).
//! - Coefficients are multiplied by a quantisation step: `step(q) = [40, 45, 51, 57, 64, 72][q % 6] * 2^(q / 6) / 64`
//!   (the H.265 level scale), `q` from the `FF03` subband header, or for `FF13` headers `base + step(q) * mult / 8`
//!   with `q` from a per-tile table coded at the start of the tile (one value per 8 plane columns and 2 rows, MED
//!   predicted, Golomb-Rice with `k` from the symbol and the gradient above, plus 4; coarser levels average 2 or 4
//!   table rows).
//! - A tile with a neighbour on the left carries one more high-pass coefficient at the start of each `HL` and `HH`
//!   row; one with a neighbour on the right carries the coefficients its edge needs, and sometimes one more, so the
//!   subband width is found by the stream ending exactly at its stated length.
//! - Samples are the synthesised values plus `2^(bits - 1)`, clipped to `bits`.

use super::crx::{self, Bits, RUN_BITS, error, next_k};

const K_LIMIT: u32 = 15;
const QP_ESCAPE_ZEROS: u32 = 23;
const QP_ESCAPE_BITS: u32 = 8;
const QP_K_LIMIT: u32 = 7;
const QP_OFFSET: i32 = 4;
const STEP_TABLE: [i64; 6] = [40, 45, 51, 57, 64, 72];
/// Bound for dequantised coefficients, far outside valid data (20 bits for 14-bit samples), so lifting cannot overflow.
const COEFFICIENT_LIMIT: i32 = 1 << 26;
const STEP_LIMIT: i64 = 1 << 20;

/// How the coefficients of a subband are scaled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quant {
    /// One quantisation parameter for the subband (`FF03` header).
    Fixed(i32),
    /// `base + step(q) * mult / 8` with `q` from the tile's table (`FF13` header).
    Table { base: i32, mult: i32 },
}

/// One coded subband: its stream (without padding) and scale.
#[derive(Clone, Copy)]
pub(super) struct Subband<'a> {
    pub data: &'a [u8],
    pub quant: Quant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ll,
    Hl,
    Lh,
    Hh,
}

/// Size and neighbours of one tile's plane, in plane samples.
#[derive(Clone, Copy, Debug)]
pub(super) struct Geometry {
    pub width: usize,
    pub height: usize,
    pub levels: usize,
    pub left: bool,
    pub right: bool,
}

/// The per-tile quantisation table of `FF13` tiles.
pub(super) struct QpTable {
    pub values: Vec<i32>,
    pub width: usize,
    pub height: usize,
}

/// Width of a band in a tile with a right neighbour: enough coefficients to synthesise `n` samples exactly.
fn needed(n: usize) -> usize {
    if n % 2 == 1 { n.div_ceil(2) } else { n / 2 + 1 }
}

/// The (low, high) widths and heights per level, finest first; widths before the right edge search and left extra.
fn level_sizes(g: Geometry) -> Vec<((usize, usize), (usize, usize))> {
    let (mut w, mut h) = (g.width, g.height);
    (0..g.levels)
        .map(|_| {
            let widths = if g.right {
                (needed(w), needed(w))
            } else {
                (w.div_ceil(2), w / 2)
            };
            let heights = (h.div_ceil(2), h / 2);
            w = widths.0;
            h = heights.0;
            (widths, heights)
        })
        .collect()
}

pub(super) struct Band {
    values: Vec<i32>,
    width: usize,
    height: usize,
}

/// The coefficients of a high-pass subband, `None` when the stream does not end exactly at its length.
fn decode_high(data: &[u8], width: usize, height: usize) -> Option<Vec<i32>> {
    let mut out = vec![0_i32; width * height];
    if width == 0 || height == 0 {
        return data.is_empty().then_some(out);
    }
    let mut r = Bits::new(data);
    let mut up = vec![0_i32; width + 1];
    let mut up_k = vec![0_u32; width + 1];
    let mut ks = vec![0_u32; width + 1];
    let (mut k, mut run_index) = (0_u32, 0_usize);
    for row in out.chunks_exact_mut(width) {
        let mut x = 0;
        while x < width {
            let left = if x > 0 { row[x - 1] } else { 0 };
            let interrupted = if x + 1 < width && left == 0 && up[x] == 0 && up[x + 1] == 0 {
                let mut n = 0;
                if r.bit() {
                    n = 1;
                    while x + n < width {
                        let block = RUN_BITS[run_index];
                        if r.bit() {
                            let full = x + n + (1 << block) <= width;
                            n = (n + (1 << block)).min(width - x);
                            if full {
                                run_index = (run_index + 1).min(RUN_BITS.len() - 1);
                            }
                        } else {
                            n += r.bits(block) as usize;
                            break;
                        }
                    }
                    n = n.min(width - x);
                    if x + n < width {
                        run_index = run_index.saturating_sub(1);
                    }
                }
                ks[x..x + n].fill(0);
                x += n;
                if x >= width {
                    break;
                }
                true
            } else {
                false
            };
            let s = r.rice(k);
            row[x] = if interrupted {
                error(s.saturating_add(1))
            } else {
                error(s)
            };
            k = next_k(k, s).min(K_LIMIT);
            if up_k[x + 1] > k + 1 {
                k += 1;
            }
            ks[x] = k;
            x += 1;
        }
        up[..width].copy_from_slice(row);
        core::mem::swap(&mut up_k, &mut ks);
        if r.exhausted() {
            return None;
        }
    }
    (r.consumed_bits().div_ceil(8) == data.len()).then_some(out)
}

fn decode_low(data: &[u8], width: usize, height: usize) -> Option<Vec<i32>> {
    let mut out = vec![0_i32; width * height];
    let bits = crx::decode_rows(data, width, height, 0, |y, row| {
        out[y * width..(y + 1) * width].copy_from_slice(row);
    })?;
    (bits.div_ceil(8) == data.len()).then_some(out)
}

/// The quantisation table at the start of an `FF13` tile: `width x height` values.
pub(super) fn decode_qp_table(data: &[u8], width: usize, height: usize) -> Option<QpTable> {
    let mut values = vec![0_i32; width * height];
    if width == 0 || height == 0 {
        return None;
    }
    let mut r = Bits::new(data);
    let mut k = 0_u32;
    let mut up = vec![0_i32; width + 2];
    let mut row = vec![0_i32; width + 2];
    let read = |r: &mut Bits, k: u32| {
        let q = r.zeros();
        if q >= QP_ESCAPE_ZEROS {
            r.bits(QP_ESCAPE_BITS)
        } else {
            (q << k) | r.bits(k)
        }
    };
    for (y, out) in values.chunks_exact_mut(width).enumerate() {
        row[0] = if y == 0 { 0 } else { up[1] };
        for x in 0..width {
            let s = read(&mut r, k);
            let predicted = if y == 0 {
                row[x]
            } else {
                let (a, b, c) = (row[x], up[x + 1], up[x]);
                (a + b - c).clamp(a.min(b), a.max(b))
            };
            row[x + 1] = (predicted + error(s)).clamp(-crx::VALUE_LIMIT, crx::VALUE_LIMIT);
            let context = if y > 0 && x + 1 < width {
                u32::midpoint(s, 2 * (up[x + 2] - up[x + 1]).unsigned_abs())
            } else {
                s
            };
            k = next_k(k, context).min(QP_K_LIMIT);
        }
        row[width + 1] = row[width] + 1;
        for (v, &q) in out.iter_mut().zip(&row[1..]) {
            *v = q + QP_OFFSET;
        }
        core::mem::swap(&mut up, &mut row);
        if r.exhausted() {
            return None;
        }
    }
    Some(QpTable { values, width, height })
}

fn step(q: i32) -> i64 {
    let q = q.max(0);
    let (base, shift) = (STEP_TABLE[(q % 6) as usize], q / 6);
    if shift >= 6 {
        base << (shift - 6).min(20)
    } else {
        base >> (6 - shift)
    }
}

fn scale(values: &mut [i32], s: i32) {
    if s != 1 {
        for v in values {
            *v = v.saturating_mul(s).clamp(-COEFFICIENT_LIMIT, COEFFICIENT_LIMIT);
        }
    }
}

/// Multiplies the coefficients of a band at `level` (1 finest) by their quantisation step.
fn dequantise(band: &mut Band, quant: Quant, level: usize, extra_left: bool, qp: Option<&QpTable>) {
    let clamp = |v: i64| v.clamp(1, STEP_LIMIT) as i32;
    match (quant, qp) {
        (Quant::Fixed(q), _) => scale(&mut band.values, clamp(step(q))),
        (Quant::Table { base, mult: 0 }, _) | (Quant::Table { base, .. }, None) => {
            scale(&mut band.values, clamp(i64::from(base)));
        }
        (Quant::Table { base, mult }, Some(t)) => {
            let rows = 1_usize << (level - 1);
            let shift = 3_usize.saturating_sub(level);
            let mut steps = vec![0_i32; t.width];
            for (y, values) in band.values.chunks_exact_mut(band.width).enumerate() {
                for (c, s) in steps.iter_mut().enumerate() {
                    let sum: i32 = (0..rows)
                        .map(|i| t.values[(y * rows + i).min(t.height - 1) * t.width + c])
                        .sum();
                    let q = sum / rows as i32;
                    *s = clamp(i64::from(base) + ((step(q) * i64::from(mult)) >> 3));
                }
                for (x, v) in values.iter_mut().enumerate() {
                    let col = (x.saturating_sub(usize::from(extra_left)) >> shift).min(t.width - 1);
                    *v = v
                        .saturating_mul(steps[col])
                        .clamp(-COEFFICIENT_LIMIT, COEFFICIENT_LIMIT);
                }
            }
        }
    }
}

/// One-dimensional 5/3 synthesis of `low` and `high` (as long as `low` or one shorter) into `out` (both lengths
/// together); `left` is the high-pass coefficient before the first one, mirrored when absent.
fn synth(low: &[i32], high: &[i32], left: Option<i32>, out: &mut [i32]) {
    let h = high.len();
    if h == 0 {
        out.copy_from_slice(&low[..out.len()]);
        return;
    }
    let mut even = low[0] - ((left.unwrap_or(high[0]) + high[0] + 2) >> 2);
    for ((pair, &l), w) in out
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(&low[1..h])
        .zip(high.windows(2))
    {
        let next = l - ((w[0] + w[1] + 2) >> 2);
        pair[0] = even;
        pair[1] = w[0] + ((even + next) >> 1);
        even = next;
    }
    let last = high[h - 1];
    out[2 * h - 2] = even;
    if let Some(&l) = low.get(h) {
        let next = l - ((last + last + 2) >> 2);
        out[2 * h - 1] = last + ((even + next) >> 1);
        out[2 * h] = next;
    } else {
        out[2 * h - 1] = last + even;
    }
}

/// Horizontal synthesis of one row of a low and a high band into `out`.
fn synth_row(low: &[i32], high: &[i32], extra_left: bool, out: &mut [i32]) {
    let (left, high) = match high.split_first() {
        Some((&first, rest)) if extra_left => (Some(first), rest),
        _ => (None, high),
    };
    synth(&low[..out.len() - high.len()], high, left, out);
}

/// One inverse level, `lh.width + hl.width` (without the left extra) columns by `ll.height + lh.height` rows, handed
/// to `emit` row by row from the top; `None` when the band sizes do not fit together.
fn inverse_level(
    ll: &Band,
    hl: &Band,
    lh: &Band,
    hh: &Band,
    extra_left: bool,
    mut emit: impl FnMut(&[i32]),
) -> Option<(usize, usize)> {
    let high_width = hl.width.checked_sub(usize::from(extra_left))?;
    let width = lh.width + high_width;
    let height = ll.height + lh.height;
    if ll.width < lh.width
        || lh.width < high_width
        || lh.width > high_width + 1
        || hh.width != hl.width
        || hl.height != ll.height
        || hh.height != lh.height
        || ll.height < lh.height
        || ll.height > lh.height + 1
    {
        return None;
    }
    let low_row = |r: usize, out: &mut [i32]| {
        synth_row(
            &ll.values[r * ll.width..][..ll.width],
            &hl.values[r * hl.width..][..hl.width],
            extra_left,
            out,
        );
    };
    let high_row = |r: usize, out: &mut [i32]| {
        synth_row(
            &lh.values[r * lh.width..][..lh.width],
            &hh.values[r * hh.width..][..hh.width],
            extra_left,
            out,
        );
    };
    let mut even = vec![0_i32; width];
    if lh.height == 0 {
        for r in 0..ll.height {
            low_row(r, &mut even);
            emit(&even);
        }
        return Some((width, height));
    }
    let mut high = vec![0_i32; width];
    let mut high_next = vec![0_i32; width];
    let mut even_next = vec![0_i32; width];
    let mut odd = vec![0_i32; width];
    high_row(0, &mut high);
    low_row(0, &mut even);
    for (e, &h) in even.iter_mut().zip(&high) {
        *e -= (h + h + 2) >> 2;
    }
    for i in 0..ll.height {
        emit(&even);
        if i >= lh.height {
            break;
        }
        if i + 1 < ll.height {
            if i + 1 < lh.height {
                high_row(i + 1, &mut high_next);
            } else {
                high_next.copy_from_slice(&high);
            }
            low_row(i + 1, &mut even_next);
            for ((e, &a), &b) in even_next.iter_mut().zip(&high).zip(&high_next) {
                *e -= (a + b + 2) >> 2;
            }
            for (((o, &h), &a), &b) in odd.iter_mut().zip(&high).zip(&even).zip(&even_next) {
                *o = h + ((a + b) >> 1);
            }
        } else {
            for ((o, &h), &a) in odd.iter_mut().zip(&high).zip(&even) {
                *o = h + a;
            }
        }
        emit(&odd);
        core::mem::swap(&mut even, &mut even_next);
        core::mem::swap(&mut high, &mut high_next);
    }
    Some((width, height))
}

/// Decodes and dequantises subband `index` of a tile plane (`LL`, then `HL`, `LH`, `HH` per level, coarsest first);
/// `None` when it does not decode to its stated length.
pub(super) fn decode_subband(index: usize, sub: &Subband, g: Geometry, qp: Option<&QpTable>) -> Option<Band> {
    if g.levels == 0 || index > 3 * g.levels || g.width == 0 || g.height == 0 {
        return None;
    }
    let (kind, level) = if index == 0 {
        (Kind::Ll, g.levels)
    } else {
        (
            [Kind::Hl, Kind::Lh, Kind::Hh][(index - 1) % 3],
            g.levels - (index - 1) / 3,
        )
    };
    let ((low_w, high_w), (low_h, high_h)) = level_sizes(g)[level - 1];
    let high_horizontal = matches!(kind, Kind::Hl | Kind::Hh);
    let extra_left = high_horizontal && g.left;
    let width = if high_horizontal { high_w } else { low_w } + usize::from(extra_left);
    let height = if matches!(kind, Kind::Ll | Kind::Hl) {
        low_h
    } else {
        high_h
    };
    let candidates = if g.right { 0..3 } else { 0..1 };
    let mut band = candidates.into_iter().find_map(|extra| {
        let w = width + extra;
        let values = if kind == Kind::Ll {
            decode_low(sub.data, w, height)
        } else {
            decode_high(sub.data, w, height)
        }?;
        Some(Band {
            values,
            width: w,
            height,
        })
    })?;
    dequantise(&mut band, sub.quant, level, extra_left, qp);
    Some(band)
}

/// Synthesises the decoded subbands of a tile plane into `width x height` samples of `bits` bits.
pub(super) fn synthesise(bands: &[Band], g: Geometry, bits: u8) -> Option<Vec<u16>> {
    if g.levels == 0 || bands.len() != 1 + 3 * g.levels {
        return None;
    }
    let (coarse, finest) = bands[1..].split_at(3 * (g.levels - 1));
    let mut ll: Option<Band> = None;
    for level in coarse.as_chunks::<3>().0 {
        let low = ll.as_ref().unwrap_or(&bands[0]);
        let mut values = Vec::new();
        let (width, height) = inverse_level(low, &level[0], &level[1], &level[2], g.left, |row| {
            values.extend_from_slice(row);
        })?;
        ll = Some(Band { values, width, height });
    }
    let bits = bits.clamp(1, 16);
    let (median, max) = (1_i32 << (bits - 1), (1_i32 << bits) - 1);
    let mut out = Vec::with_capacity(g.width * g.height);
    let low = ll.as_ref().unwrap_or(&bands[0]);
    let (width, height) = inverse_level(low, &finest[0], &finest[1], &finest[2], g.left, |row| {
        if let Some(row) = row.get(..g.width) {
            out.extend(row.iter().map(|&v| (v + median).clamp(0, max) as u16));
        }
    })?;
    (width >= g.width && height == g.height).then_some(out)
}

#[cfg(test)]
fn decode_plane(subbands: &[Subband], g: Geometry, bits: u8, qp: Option<&QpTable>) -> Option<Vec<u16>> {
    let bands = subbands
        .iter()
        .enumerate()
        .map(|(i, sub)| decode_subband(i, sub, g, qp))
        .collect::<Option<Vec<_>>>()?;
    synthesise(&bands, g, bits)
}

#[cfg(test)]
pub(super) mod tests {
    use super::{
        super::crx::{
            symbol,
            tests::{Writer, encode_plane},
        },
        *,
    };

    /// The encoder side of the high-pass subband rules.
    fn encode_high(values: &[i32], width: usize, height: usize) -> Vec<u8> {
        let mut w = Writer::default();
        let mut up = vec![0_i32; width + 1];
        let mut up_k = vec![0_u32; width + 1];
        let mut ks = vec![0_u32; width + 1];
        let (mut k, mut run_index) = (0_u32, 0_usize);
        for row in values.chunks_exact(width).take(height) {
            let mut x = 0;
            while x < width {
                let left = if x > 0 { row[x - 1] } else { 0 };
                let interrupted = if x + 1 < width && left == 0 && up[x] == 0 && up[x + 1] == 0 {
                    let n = row[x..].iter().take_while(|&&v| v == 0).count();
                    if n == 0 {
                        w.put(0, 1);
                    } else {
                        w.put(1, 1);
                        let mut covered = 1;
                        while x + covered < width {
                            let block = 1 << RUN_BITS[run_index];
                            if n - covered >= block {
                                w.put(1, 1);
                                covered += block;
                                run_index = (run_index + 1).min(RUN_BITS.len() - 1);
                            } else if x + n == width {
                                w.put(1, 1);
                                break;
                            } else {
                                w.put(0, 1);
                                w.put((n - covered) as u32, RUN_BITS[run_index]);
                                break;
                            }
                        }
                        if x + n < width {
                            run_index = run_index.saturating_sub(1);
                        }
                    }
                    ks[x..x + n].fill(0);
                    x += n;
                    if x >= width {
                        break;
                    }
                    true
                } else {
                    false
                };
                let s = symbol(row[x]) - u32::from(interrupted);
                w.rice(k, s);
                k = next_k(k, s).min(K_LIMIT);
                if up_k[x + 1] > k + 1 {
                    k += 1;
                }
                ks[x] = k;
                x += 1;
            }
            up[..width].copy_from_slice(row);
            core::mem::swap(&mut up_k, &mut ks);
        }
        w.finish()
    }

    /// Forward 5/3 lifting of one line with symmetric extension: (low, high).
    fn analyse_line(signal: &[i32]) -> (Vec<i32>, Vec<i32>) {
        let n = signal.len();
        let high: Vec<i32> = (0..n / 2)
            .map(|i| {
                let right = if 2 * i + 2 < n {
                    signal[2 * i + 2]
                } else {
                    signal[2 * i]
                };
                signal[2 * i + 1] - ((signal[2 * i] + right) >> 1)
            })
            .collect();
        let low = (0..n.div_ceil(2))
            .map(|i| {
                if high.is_empty() {
                    return signal[0];
                }
                let last = high.len() - 1;
                signal[2 * i] + ((high[i.saturating_sub(1).min(last)] + high[i.min(last)] + 2) >> 2)
            })
            .collect();
        (low, high)
    }

    /// One forward level (columns, then rows): `LL`, `HL`, `LH`, `HH` with their widths.
    fn analyse(plane: &[i32], width: usize, height: usize) -> [(Vec<i32>, usize); 4] {
        let mut low_rows = vec![Vec::new(); height.div_ceil(2)];
        let mut high_rows = vec![Vec::new(); height / 2];
        for x in 0..width {
            let column: Vec<i32> = (0..height).map(|y| plane[y * width + x]).collect();
            let (low, high) = analyse_line(&column);
            for (r, v) in low.into_iter().enumerate() {
                low_rows[r].push(v);
            }
            for (r, v) in high.into_iter().enumerate() {
                high_rows[r].push(v);
            }
        }
        let split = |rows: &[Vec<i32>]| {
            let (mut l, mut h) = (Vec::new(), Vec::new());
            for row in rows {
                let (a, b) = analyse_line(row);
                l.extend(a);
                h.extend(b);
            }
            (l, h)
        };
        let (ll, hl) = split(&low_rows);
        let (lh, hh) = split(&high_rows);
        [
            (ll, width.div_ceil(2)),
            (hl, width / 2),
            (lh, width.div_ceil(2)),
            (hh, width / 2),
        ]
    }

    /// Losslessly coded subband streams (quantisation step 1) of a single-tile plane, `LL` first.
    pub(in super::super) fn encode_wavelet_plane(
        samples: &[u16],
        width: usize,
        height: usize,
        levels: usize,
    ) -> Vec<Vec<u8>> {
        let median = 1_i32 << 13;
        let mut plane: Vec<i32> = samples.iter().map(|&v| i32::from(v) - median).collect();
        let (mut w, mut h) = (width, height);
        let mut levels_out = Vec::new();
        for _ in 0..levels {
            let [ll, hl, lh, hh] = analyse(&plane, w, h);
            let (lw, lh_rows) = (w.div_ceil(2), h.div_ceil(2));
            levels_out.push([(hl.0, hl.1, lh_rows), (lh.0, lh.1, h / 2), (hh.0, hh.1, h / 2)]);
            plane = ll.0;
            w = lw;
            h = lh_rows;
        }
        let low: Vec<u16> = plane
            .iter()
            .map(|&v| u16::try_from(v + 32768).expect("LL in range"))
            .collect();
        let mut streams = vec![encode_plane(&low, w, h, 16)];
        for level in levels_out.iter().rev() {
            for (values, bw, bh) in level {
                streams.push(encode_high(values, *bw, *bh));
            }
        }
        streams
    }

    #[test]
    fn high_bands_round_trip() {
        for (width, height) in [(1, 1), (2, 3), (9, 4), (40, 7), (130, 5)] {
            let values: Vec<i32> = (0..width * height)
                .map(|i| match (i * 7919) % 23 {
                    0..=13 => 0,
                    14 => 300 - (i % 600) as i32,
                    n => n as i32 - 18,
                })
                .collect();
            let data = encode_high(&values, width, height);
            assert_eq!(decode_high(&data, width, height), Some(values), "{width}x{height}");
        }
        let zeros = vec![0; 64 * 3];
        let data = encode_high(&zeros, 64, 3);
        assert_eq!(decode_high(&data, 64, 3), Some(zeros));
    }

    #[test]
    fn single_tile_planes_round_trip() {
        for (width, height, levels) in [(37, 21, 3), (64, 16, 3), (9, 9, 1), (20, 13, 2)] {
            let plane = super::super::crx::tests::test_plane(width, height, (width * height) as u32);
            let streams = encode_wavelet_plane(&plane, width, height, levels);
            let subbands: Vec<Subband> = streams
                .iter()
                .map(|data| Subband {
                    data,
                    quant: Quant::Fixed(4),
                })
                .collect();
            let g = Geometry {
                width,
                height,
                levels,
                left: false,
                right: false,
            };
            assert_eq!(decode_plane(&subbands, g, 14, None), Some(plane), "{width}x{height}");
        }
    }

    #[test]
    fn synthesis_inverts_the_forward_lifting() {
        for n in 1..12 {
            let signal: Vec<i32> = (0..n).map(|i| (i * 37 % 11) as i32 - 5).collect();
            let (low, high) = analyse_line(&signal);
            let mut out = vec![0; n];
            synth(&low, &high, None, &mut out);
            assert_eq!(out, signal, "{n}");
        }
    }

    #[test]
    fn steps_follow_the_level_scale() {
        assert_eq!(step(4), 1);
        assert_eq!(step(10), 2);
        assert_eq!(step(26), 12);
        assert_eq!(step(32), 25);
        assert_eq!(step(36), 40);
        assert_eq!(step(40), 64);
        assert_eq!(step(-3), 0);
    }

    #[test]
    fn needed_widths_cover_the_edge() {
        assert_eq!(needed(1572), 787);
        assert_eq!(needed(787), 394);
        assert_eq!(needed(394), 198);
        assert_eq!(needed(1782), 892);
        assert_eq!(needed(893), 447);
    }

    #[test]
    fn garbage_fails_without_panicking() {
        let data: Vec<u8> = (0..300).map(|i| (i * 91 + 7) as u8).collect();
        let subbands: Vec<Subband> = (0..10)
            .map(|i| Subband {
                data: &data[i * 30..(i + 1) * 30],
                quant: Quant::Fixed(20),
            })
            .collect();
        for (left, right) in [(false, false), (true, false), (false, true), (true, true)] {
            let g = Geometry {
                width: 37,
                height: 21,
                levels: 3,
                left,
                right,
            };
            let _ = decode_plane(&subbands, g, 14, None);
        }
        let _ = decode_qp_table(&data, 5, 9);
        let g = Geometry {
            width: 8,
            height: 8,
            levels: 3,
            left: false,
            right: false,
        };
        assert!(decode_plane(&subbands[..4], g, 14, None).is_none());
    }
}
