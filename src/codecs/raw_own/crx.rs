//! Lossless planes of Canon's CRX codec (CR3 with `CMP1` wavelet levels 0). Each colour plane of a tile is coded on
//! its own, in raster order, with a JPEG-LS like scheme worked out from sample files against LibRaw's output (no
//! specification exists; Laurent Clévy's description and Canon's patent US 2016/0323602 only outline it):
//!
//! - Rows start from a virtual row above the plane holding `1 << (bits - 1)`. At the first column the left neighbour
//!   is the sample above; past the last column there is no `d`.
//! - Run mode when left, above and above-right are equal: a `0` bit is a run of length 0; a `1` bit is one sample,
//!   then `1` bits add `1 << RUN_BITS[index]` samples each (the index grows after a whole block) until a `0` bit,
//!   followed by `RUN_BITS[index]` bits of remaining length. A run that reaches the end of the row needs no `0`.
//!   After a run of one or more samples that ends inside the row the index goes down by one. The sample ending the
//!   run is predicted by the sample above.
//! - Other samples are predicted by the median edge detector of left, above and above-left.
//! - Errors are mapped to `2e` or `-2e - 1` and Golomb-Rice coded: zeros, a `1`, `k` low bits; 41 zeros mean the
//!   symbol follows in 21 bits.
//! - `k` adapts before each coded sample from a predicted symbol `p`: the left symbol halved plus the halved
//!   (rounded up) symbol of the sample above relative to its own left neighbour (in row 0 the left symbol alone, at
//!   the first column the last symbol of the row before, unhalved); `k` drops by one when `2p < 1 << k` and else
//!   rises to the smallest `n` with `p >> n <= 2`, by at most two. Run samples have symbol 0; for the sample after a
//!   run, `k` is adapted at the run's first position; after a run reaching the row end the next row starts without
//!   adapting.

pub(super) const RUN_BITS: [u32; 32] = [
    0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const ESCAPE_ZEROS: u32 = 41;
const ESCAPE_BITS: u32 = 21;
/// Bound for decoded values, far outside every valid sample, so damaged streams cannot overflow the arithmetic.
pub(super) const VALUE_LIMIT: i32 = 1 << 20;

pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    have: u32,
    overrun: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            acc: 0,
            have: 0,
            overrun: 0,
        }
    }

    #[inline(always)]
    fn refill(&mut self) {
        if self.have > 56 {
            return;
        }
        if let Some(chunk) = self.data.get(self.at..self.at + 8) {
            let word = u64::from_be_bytes(chunk.try_into().unwrap_or([0; 8]));
            self.acc |= word >> self.have;
            let take = (63 - self.have) / 8;
            self.at += take as usize;
            self.have += take * 8;
            return;
        }
        while self.have <= 56 {
            let byte = if let Some(&b) = self.data.get(self.at) {
                b
            } else {
                self.overrun += 1;
                0
            };
            self.at += 1;
            self.acc |= u64::from(byte) << (56 - self.have);
            self.have += 8;
        }
    }

    #[inline(always)]
    fn consume(&mut self, n: u32) {
        self.acc = if n >= 64 { 0 } else { self.acc << n };
        self.have -= n;
    }

    #[inline(always)]
    pub(super) fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.refill();
        let value = (self.acc >> (64 - n)) as u32;
        self.consume(n);
        value
    }

    #[inline(always)]
    pub(super) fn bit(&mut self) -> bool {
        self.bits(1) == 1
    }

    /// Zeros before the next `1` (which is consumed); stops counting past the end of the data.
    fn zeros(&mut self) -> u32 {
        let mut count = 0_u32;
        loop {
            self.refill();
            let lead = self.acc.leading_zeros();
            if lead < self.have {
                self.consume(lead + 1);
                return count + lead;
            }
            count += self.have;
            self.consume(self.have);
            if self.overrun > 16 {
                return count;
            }
        }
    }

    #[inline(always)]
    pub(super) fn rice(&mut self, k: u32) -> u32 {
        self.refill();
        let lead = self.acc.leading_zeros();
        if lead < ESCAPE_ZEROS && lead + 1 + k <= self.have {
            self.consume(lead + 1);
            let low = if k == 0 { 0 } else { (self.acc >> (64 - k)) as u32 };
            self.consume(k);
            return (lead << k) | low;
        }
        self.rice_slow(k)
    }

    #[cold]
    fn rice_slow(&mut self, k: u32) -> u32 {
        let q = self.zeros();
        if q >= ESCAPE_ZEROS {
            return self.bits(ESCAPE_BITS);
        }
        (q << k) | self.bits(k)
    }

    /// Number of bits read so far.
    pub(super) fn consumed_bits(&self) -> usize {
        (self.at * 8).saturating_sub(self.have as usize)
    }

    pub(super) fn exhausted(&self) -> bool {
        self.at.saturating_sub(self.have as usize / 8) > self.data.len()
    }
}

#[inline(always)]
pub(super) fn next_k(k: u32, predicted: u32) -> u32 {
    if predicted >> k == 0 {
        return if k > 0 && 2 * predicted < (1 << k) { k - 1 } else { k };
    }
    let mut n = k;
    while predicted >> n > 2 && n < ESCAPE_BITS {
        n += 1;
    }
    n.min(k + 2)
}

fn symbol(error: i32) -> u32 {
    if error >= 0 {
        (error as u32) << 1
    } else {
        ((-(error as i64)) * 2 - 1) as u32
    }
}

pub(super) fn error(symbol: u32) -> i32 {
    if symbol & 1 == 0 {
        (symbol >> 1) as i32
    } else {
        -(((symbol >> 1) + 1) as i32)
    }
}

/// The median edge detector: the gradient prediction `a + b - c` limited to the range of `a` and `b`.
fn median(a: i32, b: i32, c: i32) -> i32 {
    (a + b - c).clamp(a.min(b), a.max(b))
}

/// Decodes one lossless plane of `width * height` samples; `Err` with the samples decoded so far when the data ends
/// before the plane does.
pub(super) fn decode_plane(data: &[u8], width: usize, height: usize, bits: u8) -> Result<Vec<u16>, Vec<u16>> {
    let to_u16 = |plane: Vec<i32>| plane.into_iter().map(|v| v.clamp(0, i32::from(u16::MAX)) as u16).collect();
    decode_signed_plane(data, width, height, bits).map(to_u16).map_err(to_u16)
}

/// A plane may read this many bits past its data (the last symbols of the last row) and still be complete.
pub(super) const END_SLACK_BITS: usize = 64;

/// The same with the samples not limited to 16 bits (the low-pass band of a wavelet can leave the range of the sensor).
pub(super) fn decode_signed_plane(data: &[u8], width: usize, height: usize, bits: u8) -> Result<Vec<i32>, Vec<i32>> {
    decode_signed_plane_measured(data, width, height, bits).0
}

/// Also returns the number of bits read, to tell a plane of the right width from one decoded with a wrong width.
pub(super) fn decode_signed_plane_measured(
    data: &[u8],
    width: usize,
    height: usize,
    bits: u8,
) -> (Result<Vec<i32>, Vec<i32>>, usize) {
    let mut out = vec![0_i32; width * height];
    if width == 0 {
        return (Ok(out), 0);
    }
    let mut reader = Bits::new(data);
    let mut up = vec![1_i32 << (bits.clamp(1, 16) - 1); width];
    let mut row = vec![0_i32; width];
    let mut up_symbols = vec![0_u32; width + 1];
    let mut symbols = vec![0_u32; width];
    let (mut k, mut run_index, mut last) = (0_u32, 0_usize, 0_u32);
    let mut skip_row = usize::MAX;
    for y in 0..height {
        let mut x = 0;
        while x < width {
            let b = up[x];
            let a = if x > 0 { row[x - 1] } else { b };
            if x + 1 < width && a == b && b == up[x + 1] {
                let predicted = if x > 0 {
                    (symbols[x - 1] >> 1) + up_symbols[x].div_ceil(2)
                } else {
                    last
                };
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
                row[x..x + n].fill(a);
                symbols[x..x + n].fill(0);
                if x > 0 || skip_row != y {
                    k = next_k(k, predicted);
                }
                x += n;
                if x >= width {
                    skip_row = y + 1;
                    break;
                }
                let s = reader.rice(k);
                row[x] = (up[x] + error(s)).clamp(-VALUE_LIMIT, VALUE_LIMIT);
                symbols[x] = s;
                last = s;
                x += 1;
                continue;
            }
            let c = if x > 0 { up[x - 1] } else { b };
            let predicted = if x == 0 {
                last
            } else if y == 0 {
                symbols[x - 1]
            } else {
                (symbols[x - 1] >> 1) + up_symbols[x].div_ceil(2)
            };
            if x > 0 || skip_row != y {
                k = next_k(k, predicted);
            }
            let s = reader.rice(k);
            row[x] = (median(a, b, c) + error(s)).clamp(-VALUE_LIMIT, VALUE_LIMIT);
            symbols[x] = s;
            last = s;
            x += 1;
        }
        out[y * width..(y + 1) * width].copy_from_slice(&row);
        up_symbols[0] = 0;
        for i in 1..width {
            up_symbols[i] = symbol(row[i] - row[i - 1]);
        }
        std::mem::swap(&mut up, &mut row);
        if y + 1 < height && reader.exhausted() {
            out[(y + 1) * width..].fill(0);
            return (Err(out), reader.consumed_bits());
        }
    }
    let used = reader.consumed_bits();
    (if used > data.len() * 8 + END_SLACK_BITS { Err(out) } else { Ok(out) }, used)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[derive(Default)]
    struct Writer {
        bytes: Vec<u8>,
        acc: u64,
        have: u32,
    }

    impl Writer {
        fn put(&mut self, value: u32, n: u32) {
            for i in (0..n).rev() {
                self.acc = (self.acc << 1) | u64::from(value.checked_shr(i).unwrap_or(0) & 1);
                self.have += 1;
                if self.have == 8 {
                    self.bytes.push(self.acc as u8);
                    self.acc = 0;
                    self.have = 0;
                }
            }
        }

        fn rice(&mut self, k: u32, s: u32) {
            if s >> k >= ESCAPE_ZEROS {
                self.put(0, ESCAPE_ZEROS);
                self.put(1, 1);
                self.put(s, ESCAPE_BITS);
            } else {
                self.put(0, s >> k);
                self.put(1, 1);
                self.put(s & ((1 << k) - 1), k);
            }
        }

        fn finish(mut self) -> Vec<u8> {
            if self.have > 0 {
                self.put(0, 8 - self.have);
            }
            self.bytes
        }
    }

    /// The encoder side of the rules in the module documentation, for round trips.
    pub(in super::super) fn encode_plane(samples: &[u16], width: usize, height: usize, bits: u8) -> Vec<u8> {
        let mut w = Writer::default();
        let mut up = vec![1_i32 << (bits - 1); width];
        let mut up_symbols = vec![0_u32; width + 1];
        let mut symbols = vec![0_u32; width];
        let (mut k, mut run_index, mut last) = (0_u32, 0_usize, 0_u32);
        let mut skip_row = usize::MAX;
        for y in 0..height {
            let row: Vec<i32> = samples[y * width..(y + 1) * width]
                .iter()
                .map(|&v| i32::from(v))
                .collect();
            let mut x = 0;
            while x < width {
                let b = up[x];
                let a = if x > 0 { row[x - 1] } else { b };
                if x + 1 < width && a == b && b == up[x + 1] {
                    let predicted = if x > 0 {
                        (symbols[x - 1] >> 1) + up_symbols[x].div_ceil(2)
                    } else {
                        last
                    };
                    let n = row[x..].iter().take_while(|&&v| v == a).count();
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
                    symbols[x..x + n].fill(0);
                    if x > 0 || skip_row != y {
                        k = next_k(k, predicted);
                    }
                    x += n;
                    if x >= width {
                        skip_row = y + 1;
                        break;
                    }
                    let s = symbol(row[x] - up[x]);
                    w.rice(k, s);
                    symbols[x] = s;
                    last = s;
                    x += 1;
                    continue;
                }
                let c = if x > 0 { up[x - 1] } else { b };
                let predicted = if x == 0 {
                    last
                } else if y == 0 {
                    symbols[x - 1]
                } else {
                    (symbols[x - 1] >> 1) + up_symbols[x].div_ceil(2)
                };
                if x > 0 || skip_row != y {
                    k = next_k(k, predicted);
                }
                let s = symbol(row[x] - median(a, b, c));
                w.rice(k, s);
                symbols[x] = s;
                last = s;
                x += 1;
            }
            up_symbols[0] = 0;
            for i in 1..width {
                up_symbols[i] = symbol(row[i] - row[i - 1]);
            }
            up = row;
        }
        w.finish()
    }

    /// Noise with flat and clipped stretches (runs, runs to the row end) and steep edges (escapes).
    pub(in super::super) fn test_plane(width: usize, height: usize, seed: u32) -> Vec<u16> {
        let mut state = seed;
        let mut next = move || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            state >> 16
        };
        (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                if x > width * 3 / 4 && y % 5 != 4 {
                    16383
                } else if (y / 3) % 4 == 1 && x < width / 3 {
                    600
                } else if x % 97 == 13 {
                    (9000 + next() % 4000) as u16
                } else {
                    (500 + next() % 40) as u16
                }
            })
            .collect()
    }

    #[test]
    fn encoded_planes_decode_to_the_input() {
        for (width, height, seed) in [(1, 3, 1), (2, 2, 2), (37, 11, 3), (130, 40, 4), (300, 9, 5)] {
            let plane = test_plane(width, height, seed);
            let data = encode_plane(&plane, width, height, 14);
            assert_eq!(decode_plane(&data, width, height, 14), Ok(plane), "{width}x{height}");
        }
    }

    #[test]
    fn symbols_map_both_ways() {
        for e in -300..300 {
            assert_eq!(error(symbol(e)), e);
        }
        assert_eq!(symbol(0), 0);
        assert_eq!(symbol(-1), 1);
        assert_eq!(symbol(1), 2);
    }

    #[test]
    fn k_follows_the_predicted_symbol() {
        assert_eq!(next_k(2, 8), 2);
        assert_eq!(next_k(2, 1), 1);
        assert_eq!(next_k(4, 8), 4);
        assert_eq!(next_k(1, 17), 3);
        assert_eq!(next_k(1, 32), 3);
        assert_eq!(next_k(0, 15357), 2);
    }

    #[test]
    fn escapes_pushing_values_up_stay_bounded() {
        let mut w = Writer::default();
        for _ in 0..200 {
            w.put(0, ESCAPE_ZEROS);
            w.put(1, 1);
            w.put((1 << ESCAPE_BITS) - 2, ESCAPE_BITS);
        }
        let _ = decode_plane(&w.finish(), 9, 20, 14);
        let k = (0..40).fold(0, |k, _| next_k(k, u32::MAX));
        assert_eq!(k, ESCAPE_BITS);
    }

    #[test]
    fn garbage_ends_without_panicking() {
        for len in [0, 1, 7, 64] {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let _ = decode_plane(&data, 33, 9, 14);
        }
        decode_plane(&[], 4, 4, 14).unwrap_err();
    }
}
