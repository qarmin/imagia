//! MQ arithmetic coder of JPEG 2000 (T.800 annex C): decoder and encoder.

use crate::prelude::*;

/// Qe, next state after an MPS, next state after an LPS, MPS switch.
const STATES: [(u32, u8, u8, bool); 47] = [
    (0x5601, 1, 1, true),
    (0x3401, 2, 6, false),
    (0x1801, 3, 9, false),
    (0x0AC1, 4, 12, false),
    (0x0521, 5, 29, false),
    (0x0221, 38, 33, false),
    (0x5601, 7, 6, true),
    (0x5401, 8, 14, false),
    (0x4801, 9, 14, false),
    (0x3801, 10, 14, false),
    (0x3001, 11, 17, false),
    (0x2401, 12, 18, false),
    (0x1C01, 13, 20, false),
    (0x1601, 29, 21, false),
    (0x5601, 15, 14, true),
    (0x5401, 16, 14, false),
    (0x5101, 17, 15, false),
    (0x4801, 18, 16, false),
    (0x3801, 19, 17, false),
    (0x3401, 20, 18, false),
    (0x3001, 21, 19, false),
    (0x2801, 22, 19, false),
    (0x2401, 23, 20, false),
    (0x2201, 24, 21, false),
    (0x1C01, 25, 22, false),
    (0x1801, 26, 23, false),
    (0x1601, 27, 24, false),
    (0x1401, 28, 25, false),
    (0x1201, 29, 26, false),
    (0x1101, 30, 27, false),
    (0x0AC1, 31, 28, false),
    (0x09C1, 32, 29, false),
    (0x08A1, 33, 30, false),
    (0x0521, 34, 31, false),
    (0x0441, 35, 32, false),
    (0x02A1, 36, 33, false),
    (0x0221, 37, 34, false),
    (0x0141, 38, 35, false),
    (0x0111, 39, 36, false),
    (0x0085, 40, 37, false),
    (0x0049, 41, 38, false),
    (0x0025, 42, 39, false),
    (0x0015, 43, 40, false),
    (0x0009, 44, 41, false),
    (0x0005, 45, 42, false),
    (0x0001, 45, 43, false),
    (0x5601, 46, 46, false),
];

/// Number of contexts of a code block: 0-8 zero coding, 9-13 sign, 14-16 refinement, 17 run length, 18 uniform.
pub(crate) const CONTEXTS: usize = 19;
pub(crate) const RUN_CONTEXT: usize = 17;
pub(crate) const UNIFORM_CONTEXT: usize = 18;

/// Qe, and the state (index << 1 | mps) after an MPS and after an LPS, for every state index and MPS value.
const TABLE: [(u16, u8, u8); 94] = {
    let mut table = [(0, 0, 0); 94];
    let mut i = 0;
    while i < 94 {
        let (qe, nmps, nlps, switch) = STATES[i / 2];
        let mps = (i & 1) as u8;
        table[i] = (qe as u16, nmps * 2 + mps, nlps * 2 + (mps ^ switch as u8));
        i += 1;
    }
    table
};

/// Probability state and MPS of every context, as `index << 1 | mps`.
#[derive(Clone)]
pub(crate) struct ContextStates {
    state: [u8; CONTEXTS],
}

impl ContextStates {
    /// Initial states of T.800 table D.7: zero coding context 0 starts at state 4, run length at 3, uniform at 46.
    pub(crate) fn new() -> Self {
        let mut state = [0u8; CONTEXTS];
        state[0] = 4 << 1;
        state[RUN_CONTEXT] = 3 << 1;
        state[UNIFORM_CONTEXT] = 46 << 1;
        Self { state }
    }
}

pub(crate) struct Decoder<'a> {
    data: &'a [u8],
    pos: usize,
    c: u32,
    a: u32,
    ct: u32,
}

impl<'a> Decoder<'a> {
    /// Starts decoding `data`; reading past its end behaves as if 0xFF bytes followed.
    pub(crate) fn new(data: &'a [u8]) -> Self {
        let mut d = Self {
            data,
            pos: 0,
            c: 0,
            a: 0,
            ct: 0,
        };
        d.c = u32::from(d.byte(0)) << 16;
        d.byte_in();
        d.c <<= 7;
        d.ct -= 7;
        d.a = 0x8000;
        d
    }

    fn byte(&self, at: usize) -> u8 {
        self.data.get(at).copied().unwrap_or(0xFF)
    }

    fn byte_in(&mut self) {
        if self.byte(self.pos) == 0xFF {
            if self.byte(self.pos + 1) > 0x8F {
                self.c += 0xFF00;
                self.ct = 8;
            } else {
                self.pos += 1;
                self.c += u32::from(self.byte(self.pos)) << 9;
                self.ct = 7;
            }
        } else {
            self.pos += 1;
            self.c += u32::from(self.byte(self.pos)) << 8;
            self.ct = 8;
        }
    }

    fn renormalize(&mut self) {
        loop {
            if self.ct == 0 {
                self.byte_in();
            }
            let shift = (self.a.leading_zeros() - 16).min(self.ct);
            self.a <<= shift;
            self.c <<= shift;
            self.ct -= shift;
            if self.a & 0x8000 != 0 {
                break;
            }
        }
    }

    #[inline(always)]
    pub(crate) fn decode(&mut self, states: &mut ContextStates, cx: usize) -> u8 {
        let state = states.state[cx];
        let (qe, next_mps, next_lps) = TABLE[usize::from(state)];
        let qe = u32::from(qe);
        let mps = state & 1;
        self.a -= qe;
        let bit;
        if (self.c >> 16) < qe {
            if self.a < qe {
                bit = mps;
                states.state[cx] = next_mps;
            } else {
                bit = 1 - mps;
                states.state[cx] = next_lps;
            }
            self.a = qe;
            self.renormalize();
        } else {
            self.c -= qe << 16;
            if self.a & 0x8000 == 0 {
                if self.a < qe {
                    bit = 1 - mps;
                    states.state[cx] = next_lps;
                } else {
                    bit = mps;
                    states.state[cx] = next_mps;
                }
                self.renormalize();
            } else {
                bit = mps;
            }
        }
        bit
    }

    /// Bytes consumed so far (the position of the byte the coder currently works on).
    pub(crate) fn position(&self) -> usize {
        self.pos
    }
}

pub(crate) struct Encoder {
    /// `out[0]` is the dummy byte before the first one (BP starts at start - 1).
    out: Vec<u8>,
    c: u32,
    a: u32,
    ct: u32,
}

/// Where a codeword segment can be cut after a pass, see [`Encoder::ending`].
#[derive(Clone, Copy, Default)]
pub(crate) struct SegmentEnd {
    keep: u32,
    tail: [u8; SEGMENT_TAIL],
    tail_len: u8,
}

/// The last byte written, which can still take a carry, and the two of the flush.
const SEGMENT_TAIL: usize = 3;

impl SegmentEnd {
    pub(crate) fn len(self) -> u32 {
        self.keep + u32::from(self.tail_len)
    }

    /// The two pieces of the shortened segment.
    pub(crate) fn pieces<'a>(&'a self, segment: &'a [u8]) -> [&'a [u8]; 2] {
        [&segment[..self.keep as usize], &self.tail[..usize::from(self.tail_len)]]
    }
}

impl Encoder {
    pub(crate) fn new() -> Self {
        Self {
            out: vec![0],
            c: 0,
            a: 0x8000,
            ct: 12,
        }
    }

    fn last(&mut self) -> &mut u8 {
        self.out.last_mut().expect("the dummy byte is always there")
    }

    fn byte_out(&mut self) {
        if *self.last() == 0xFF {
            self.out.push((self.c >> 20) as u8);
            self.c &= 0xF_FFFF;
            self.ct = 7;
        } else if self.c < 0x800_0000 {
            self.out.push((self.c >> 19) as u8);
            self.c &= 0x7_FFFF;
            self.ct = 8;
        } else {
            *self.last() += 1;
            if *self.last() == 0xFF {
                self.c &= 0x7FF_FFFF;
                self.out.push((self.c >> 20) as u8);
                self.c &= 0xF_FFFF;
                self.ct = 7;
            } else {
                self.out.push((self.c >> 19) as u8);
                self.c &= 0x7_FFFF;
                self.ct = 8;
            }
        }
    }

    #[inline(always)]
    fn renormalize(&mut self) {
        loop {
            let shift = (self.a.leading_zeros() - 16).min(self.ct);
            self.a <<= shift;
            self.c <<= shift;
            self.ct -= shift;
            if self.ct == 0 {
                self.byte_out();
            }
            if self.a & 0x8000 != 0 {
                break;
            }
        }
    }

    #[inline(always)]
    pub(crate) fn encode(&mut self, states: &mut ContextStates, cx: usize, bit: u8) {
        let state = states.state[cx];
        let (qe, next_mps, next_lps) = TABLE[usize::from(state)];
        let qe = u32::from(qe);
        self.a -= qe;
        if bit == state & 1 {
            if self.a & 0x8000 == 0 {
                if self.a < qe {
                    self.a = qe;
                } else {
                    self.c += qe;
                }
                states.state[cx] = next_mps;
                self.renormalize();
            } else {
                self.c += qe;
            }
        } else {
            if self.a < qe {
                self.c += qe;
            } else {
                self.a = qe;
            }
            states.state[cx] = next_lps;
            self.renormalize();
        }
    }

    /// Bytes that decode everything coded so far: those written plus the up to four still held in the registers.
    pub(crate) fn len_estimate(&self) -> u32 {
        self.out.len() as u32 - 1 + 5
    }

    /// The end of the segment if it stopped after what was coded so far: how many of the bytes written stay and the bytes that follow them.
    pub(crate) fn ending(&self) -> SegmentEnd {
        let start = self.out.len() - 1;
        let tail = Self {
            out: vec![0, self.out[start]],
            ..*self
        };
        let bytes = tail.finish();
        // the dummy byte in front of the first real one is no part of the segment
        let skip = usize::from(start == 0);
        let mut end = SegmentEnd {
            keep: start.saturating_sub(1) as u32,
            ..SegmentEnd::default()
        };
        for (slot, &byte) in end.tail.iter_mut().zip(&bytes[skip..]) {
            *slot = byte;
            end.tail_len += 1;
        }
        end
    }

    /// Terminates the stream (T.800 C.2.9) and returns its bytes without the dummy byte and a trailing 0xFF.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        let temp = self.c + self.a;
        self.c |= 0xFFFF;
        if self.c >= temp {
            self.c -= 0x8000;
        }
        self.c <<= self.ct;
        self.byte_out();
        self.c <<= self.ct;
        self.byte_out();
        if *self.last() == 0xFF {
            self.out.pop();
        }
        self.out.remove(0);
        self.out
    }
}

impl Encoder {
    /// Predictable termination (T.800 D.4.2, style 0x10): the registers are shifted out completely, so a decoder can
    /// check that the segment ended where expected. The last byte written is not part of the segment.
    pub(crate) fn finish_predictable(mut self) -> Vec<u8> {
        let mut k = 12 - self.ct as i32;
        while k > 0 {
            self.c <<= self.ct;
            self.ct = 0;
            self.byte_out();
            k -= self.ct as i32;
        }
        if *self.last() != 0xFF {
            self.byte_out();
        }
        self.out.pop();
        self.out.remove(0);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(state: &mut u64) -> u32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 33) as u32
    }

    #[test]
    fn decoder_returns_what_the_encoder_coded() {
        for (seed, skew) in [(1u64, 2u32), (2, 8), (3, 64), (4, 1000)] {
            let mut s = seed;
            let symbols: Vec<(usize, u8)> = (0..5000)
                .map(|_| {
                    let cx = lcg(&mut s) as usize % CONTEXTS;
                    let bit = u8::from(lcg(&mut s).is_multiple_of(skew));
                    (cx, bit)
                })
                .collect();
            let mut enc = Encoder::new();
            let mut states = ContextStates::new();
            for &(cx, bit) in &symbols {
                enc.encode(&mut states, cx, bit);
            }
            let bytes = enc.finish();
            let mut dec = Decoder::new(&bytes);
            let mut states = ContextStates::new();
            for (i, &(cx, bit)) in symbols.iter().enumerate() {
                assert_eq!(dec.decode(&mut states, cx), bit, "symbol {i} skew {skew}");
            }
        }
    }

    #[test]
    fn empty_and_tiny_streams_round_trip() {
        for n in 0..40usize {
            let mut enc = Encoder::new();
            let mut states = ContextStates::new();
            for i in 0..n {
                enc.encode(&mut states, UNIFORM_CONTEXT, (i % 3 == 0) as u8);
            }
            let bytes = enc.finish();
            let mut dec = Decoder::new(&bytes);
            let mut states = ContextStates::new();
            for i in 0..n {
                assert_eq!(dec.decode(&mut states, UNIFORM_CONTEXT), (i % 3 == 0) as u8);
            }
        }
    }
}
