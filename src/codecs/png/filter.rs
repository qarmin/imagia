//! PNG scanline filters (None, Sub, Up, Average, Paeth), forward and inverse.

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (i16::from(a), i16::from(b), i16::from(c));
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Reverses filter `kind` in place; `prev` is the previous unfiltered row (zeros for the first). False for an unknown filter.
pub(super) fn unfilter(kind: u8, bpp: usize, cur: &mut [u8], prev: &[u8]) -> bool {
    match kind {
        0 => {}
        1 => {
            for i in bpp..cur.len() {
                cur[i] = cur[i].wrapping_add(cur[i - bpp]);
            }
        }
        2 => {
            for (c, &p) in cur.iter_mut().zip(prev) {
                *c = c.wrapping_add(p);
            }
        }
        3 => {
            for i in 0..cur.len() {
                let left = if i >= bpp { u16::from(cur[i - bpp]) } else { 0 };
                cur[i] = cur[i].wrapping_add(u16::midpoint(left, u16::from(prev[i])) as u8);
            }
        }
        4 => {
            for i in 0..cur.len() {
                let (left, upleft) = if i >= bpp {
                    (cur[i - bpp], prev[i - bpp])
                } else {
                    (0, 0)
                };
                cur[i] = cur[i].wrapping_add(paeth(left, prev[i], upleft));
            }
        }
        _ => return false,
    }
    true
}

/// Filters `cur` with `kind` into `out` (same length).
pub(super) fn filter(kind: u8, bpp: usize, cur: &[u8], prev: &[u8], out: &mut [u8]) {
    for i in 0..cur.len() {
        let left = if i >= bpp { cur[i - bpp] } else { 0 };
        let upleft = if i >= bpp { prev[i - bpp] } else { 0 };
        let predictor = match kind {
            0 => 0,
            1 => left,
            2 => prev[i],
            3 => left.midpoint(prev[i]),
            _ => paeth(left, prev[i], upleft),
        };
        out[i] = cur[i].wrapping_sub(predictor);
    }
}

/// Picks the filter with the smallest sum of absolute residuals (the usual heuristic) and writes it to `out`.
pub(super) fn filter_best(bpp: usize, cur: &[u8], prev: &[u8], out: &mut [u8], scratch: &mut [u8]) -> u8 {
    let mut best = (u64::MAX, 0);
    for kind in 0..5u8 {
        filter(kind, bpp, cur, prev, scratch);
        let cost: u64 = scratch.iter().map(|&b| u64::from((b as i8).unsigned_abs())).sum();
        if cost < best.0 {
            best = (cost, kind);
            out.copy_from_slice(scratch);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filter_round_trips() {
        let prev: Vec<u8> = (0..37u32).map(|i| (i * 53 % 251) as u8).collect();
        let cur: Vec<u8> = (0..37u32).map(|i| (i * 97 % 241) as u8).collect();
        for bpp in [1, 2, 3, 4, 6, 8] {
            for kind in 0..5 {
                let mut filtered = vec![0; cur.len()];
                filter(kind, bpp, &cur, &prev, &mut filtered);
                assert!(unfilter(kind, bpp, &mut filtered, &prev));
                assert_eq!(filtered, cur, "filter {kind} bpp {bpp}");
            }
        }
    }
}
