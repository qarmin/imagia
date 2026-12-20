// Derived from OpenJPH (https://github.com/aous72/OpenJPH, BSD-2-Clause; copyright Aous Naman, Kakadu Software and
// the University of New South Wales) through its Rust port htj2k. Text: LICENSE_THIRD_PARTY (openjph-LICENSE-BSD-2-Clause.txt),
// details in LICENSE_THIRD_PARTY.

//! HT (ITU-T T.814) block encoder, cleanup pass only, scalar, for 32-bit samples. The codeword segment is written
//! as `OpenJPH` writes it: `MagSgn` bytes, then MEL bytes, then the VLC bytes in reverse order, with the length of the
//! MEL and VLC parts in the last two nibbles (the interface locator word).
use super::ht_enc_tables::{UVLC_ENC, VLC_ENC0, VLC_ENC1};
use crate::prelude::*;

const MEL_EXP: [i32; 13] = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5];

struct Mel {
    buf: Vec<u8>,
    remaining_bits: i32,
    tmp: i32,
    run: i32,
    k: i32,
    threshold: i32,
}

impl Mel {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            remaining_bits: 8,
            tmp: 0,
            run: 0,
            k: 0,
            threshold: 1,
        }
    }

    fn emit_bit(&mut self, v: i32) {
        self.tmp = (self.tmp << 1) + v;
        self.remaining_bits -= 1;
        if self.remaining_bits == 0 {
            self.buf.push(self.tmp as u8);
            self.remaining_bits = if self.tmp == 0xFF { 7 } else { 8 };
            self.tmp = 0;
        }
    }

    fn encode(&mut self, bit: bool) {
        if bit {
            self.emit_bit(0);
            let mut t = MEL_EXP[self.k as usize];
            while t > 0 {
                t -= 1;
                self.emit_bit((self.run >> t) & 1);
            }
            self.run = 0;
            self.k = (self.k - 1).max(0);
        } else {
            self.run += 1;
            if self.run >= self.threshold {
                self.emit_bit(1);
                self.run = 0;
                self.k = (self.k + 1).min(12);
            }
        }
        self.threshold = 1 << MEL_EXP[self.k as usize];
    }
}

/// The VLC bytes in the order they are written; the output has them reversed.
struct Vlc {
    buf: Vec<u8>,
    used_bits: i32,
    acc: i32,
    last_greater_than_8f: bool,
}

impl Vlc {
    fn new() -> Self {
        Self {
            buf: vec![0xFF],
            used_bits: 4,
            acc: 0xF,
            last_greater_than_8f: true,
        }
    }

    fn encode(&mut self, mut cwd: i32, mut cwd_len: i32) {
        while cwd_len > 0 {
            let mut avail_bits = 8 - i32::from(self.last_greater_than_8f) - self.used_bits;
            let t = avail_bits.min(cwd_len);
            self.acc |= (cwd & ((1 << t) - 1)) << self.used_bits;
            self.used_bits += t;
            avail_bits -= t;
            cwd_len -= t;
            cwd >>= t;
            if avail_bits == 0 {
                if self.last_greater_than_8f && self.acc != 0x7F {
                    self.last_greater_than_8f = false;
                    continue;
                }
                self.buf.push(self.acc as u8);
                self.last_greater_than_8f = self.acc > 0x8F;
                self.acc = 0;
                self.used_bits = 0;
            }
        }
    }

    fn encode_u8(&mut self, cwd: u8, cwd_len: u8) {
        self.encode(i32::from(cwd), i32::from(cwd_len));
    }
}

fn terminate_mel_vlc(mel: &mut Mel, vlc: &mut Vlc) {
    if mel.run > 0 {
        mel.emit_bit(1);
    }
    let vlc_tmp = vlc.acc;
    mel.tmp <<= mel.remaining_bits;
    let mel_mask = (0xFF << mel.remaining_bits) & 0xFF;
    let vlc_mask = 0xFF >> (8 - vlc.used_bits);
    if (mel_mask | vlc_mask) == 0 {
        return;
    }
    let fuse = mel.tmp | vlc_tmp;
    if (((fuse ^ mel.tmp) & mel_mask) | ((fuse ^ vlc_tmp) & vlc_mask)) == 0 && fuse != 0xFF && vlc.buf.len() > 1 {
        mel.buf.push(fuse as u8);
    } else {
        mel.buf.push(mel.tmp as u8);
        vlc.buf.push(vlc_tmp as u8);
    }
}

struct MagSgn {
    buf: Vec<u8>,
    max_bits: i32,
    used_bits: i32,
    acc: u64,
}

impl MagSgn {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            max_bits: 8,
            used_bits: 0,
            acc: 0,
        }
    }

    fn encode(&mut self, mut cwd: u64, mut cwd_len: i32) {
        while cwd_len > 0 {
            let t = (self.max_bits - self.used_bits).min(cwd_len);
            self.acc |= (cwd & ((1u64 << t) - 1)) << self.used_bits;
            self.used_bits += t;
            cwd >>= t;
            cwd_len -= t;
            if self.used_bits >= self.max_bits {
                let byte = (self.acc & ((1u64 << self.max_bits) - 1)) as u8;
                self.buf.push(byte);
                self.acc >>= self.max_bits;
                self.used_bits -= self.max_bits;
                self.max_bits = if byte == 0xFF { 7 } else { 8 };
            }
        }
    }

    fn terminate(&mut self) {
        if self.used_bits != 0 {
            let t = self.max_bits - self.used_bits;
            let tmp = self.acc as u32 | ((0xFF & ((1u32 << t) - 1)) << self.used_bits);
            if tmp != 0xFF {
                self.buf.push(tmp as u8);
            }
        } else if self.max_bits == 7 {
            self.buf.pop();
        }
    }
}

/// The state of the two quads that are coded together: samples 0 to 3 are the first quad (column by column, top then
/// bottom), 4 to 7 the second.
#[derive(Default)]
struct Quads {
    e_qmax: [i32; 2],
    e_q: [i32; 8],
    rho: [i32; 2],
    s: [u64; 8],
}

impl Quads {
    /// `t` is the magnitude with the sign in bit 31; the cleanup pass is at bit plane 0.
    fn add(&mut self, n: usize, t: u32) {
        let val = t.wrapping_add(t) & !1;
        if val != 0 {
            let val = val - 1;
            let e_q = 32 - val.leading_zeros() as i32;
            let q = n >> 2;
            self.rho[q] += 1 << (n & 3);
            self.e_q[n] = e_q;
            self.e_qmax[q] = self.e_qmax[q].max(e_q);
            self.s[n] = u64::from(val - 1 + (t >> 31));
        }
    }

    fn eps(&self, q: usize, u_q: i32) -> i32 {
        if u_q <= 0 {
            return 0;
        }
        let m = self.e_qmax[q];
        (0..4).fold(0, |eps, i| eps | (i32::from(self.e_q[4 * q + i] == m) << i))
    }

    fn code_quad(&self, q: usize, table: &[u16; 2048], c_q: i32, eps: i32, u_cap: i32, coder: &mut Coder) {
        let rho = self.rho[q];
        let tuple = i32::from(table[((c_q << 8) + (rho << 4) + eps) as usize]);
        coder.vlc.encode(tuple >> 8, (tuple >> 4) & 7);
        if c_q == 0 {
            coder.mel.encode(rho != 0);
        }
        for i in 0..4 {
            let m = if rho & (1 << i) != 0 {
                u_cap - ((tuple >> i) & 1)
            } else {
                0
            };
            coder.ms.encode(self.s[4 * q + i] & ((1u64 << m) - 1), m);
        }
    }
}

struct Coder {
    mel: Mel,
    vlc: Vlc,
    ms: MagSgn,
}

fn code_uvlc(vlc: &mut Vlc, u_q0: i32, u_q1: i32, initial_row: bool) {
    if initial_row && u_q0 > 2 && u_q1 > 2 {
        let (a, b) = (UVLC_ENC[(u_q0 - 2) as usize], UVLC_ENC[(u_q1 - 2) as usize]);
        vlc.encode_u8(a.pre, a.pre_len);
        vlc.encode_u8(b.pre, b.pre_len);
        vlc.encode_u8(a.suf, a.suf_len);
        vlc.encode_u8(b.suf, b.suf_len);
    } else if initial_row && u_q0 > 2 && u_q1 > 0 {
        let a = UVLC_ENC[u_q0 as usize];
        vlc.encode_u8(a.pre, a.pre_len);
        vlc.encode(u_q1 - 1, 1);
        vlc.encode_u8(a.suf, a.suf_len);
    } else {
        let (a, b) = (UVLC_ENC[u_q0 as usize], UVLC_ENC[u_q1 as usize]);
        vlc.encode_u8(a.pre, a.pre_len);
        vlc.encode_u8(b.pre, b.pre_len);
        vlc.encode_u8(a.suf, a.suf_len);
        vlc.encode_u8(b.suf, b.suf_len);
    }
}

fn sign_magnitude(c: i32) -> u32 {
    c.unsigned_abs() | (u32::from(c < 0) << 31)
}

/// Encodes a `w` x `h` block (row-major signed values, magnitudes below 2^30) with the HT cleanup pass at bit plane
/// 0. Returns the codeword segment and the number of magnitude bit planes of the block (the bit length of the
/// largest magnitude); an all-zero block gives `(vec![], 0)` and is not coded at all.
pub(crate) fn encode_block(coefficients: &[i32], w: usize, h: usize) -> (Vec<u8>, u32) {
    let largest = coefficients.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if largest == 0 || w == 0 || h == 0 {
        return (Vec::new(), 0);
    }
    let numbps = 32 - largest.leading_zeros();
    (
        cleanup_segment(w, h, &|x, y| sign_magnitude(coefficients[y * w + x])),
        numbps,
    )
}

/// Encodes the block as a cleanup pass one bit plane above the end (magnitudes halved) followed by one significance
/// propagation and one magnitude refinement pass at the last bit plane. Returns the cleanup segment and the segment
/// of the two refinement passes, or `None` when no magnitude reaches 2 (use [`encode_block`]). Samples of magnitude 1
/// without a significant neighbour after the cleanup pass are lost (decoded as 0).
pub(crate) fn encode_block_refined(coefficients: &[i32], w: usize, h: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    if w == 0 || h == 0 || coefficients.iter().all(|c| c.unsigned_abs() < 2) {
        return None;
    }
    let halved = |x: usize, y: usize| {
        let c = coefficients[y * w + x];
        sign_magnitude(if c < 0 { -(c.abs() >> 1) } else { c >> 1 })
    };
    let cleanup = cleanup_segment(w, h, &halved);
    let mut significant: Vec<bool> = coefficients.iter().map(|c| c.unsigned_abs() >= 2).collect();
    let mut propagation = Forward::new();
    let mut refinement = Reverse::new();
    let at = |significant: &[bool], x: isize, y: isize| {
        x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && significant[y as usize * w + x as usize]
    };
    let before = significant.clone();
    let mut y0 = 0;
    while y0 < h {
        let mut x0 = 0;
        while x0 < w {
            let mut found = Vec::new();
            for x in x0..(x0 + 4).min(w) {
                for y in y0..(y0 + 4).min(h) {
                    if significant[y * w + x] {
                        continue;
                    }
                    let (xi, yi) = (x as isize, y as isize);
                    let neighbour = (-1..=1).any(|dy| (-1..=1).any(|dx| at(&significant, xi + dx, yi + dy)));
                    if !neighbour {
                        continue;
                    }
                    let one = coefficients[y * w + x] != 0;
                    propagation.bit(one);
                    if one {
                        significant[y * w + x] = true;
                        found.push((x, y));
                    }
                }
            }
            for (x, y) in found {
                propagation.bit(coefficients[y * w + x] < 0);
            }
            x0 += 4;
        }
        y0 += 4;
    }
    let mut y0 = 0;
    while y0 < h {
        for x in 0..w {
            for y in y0..(y0 + 4).min(h) {
                if before[y * w + x] {
                    refinement.bit(coefficients[y * w + x].unsigned_abs() & 1 != 0);
                }
            }
        }
        y0 += 4;
    }
    let mut segment = propagation.finish();
    segment.extend(refinement.finish().iter().rev());
    Some((cleanup, segment))
}

/// Bits written forwards with a stuffed zero bit after every 0xFF byte (the reader of the significance propagation
/// pass).
struct Forward {
    buf: Vec<u8>,
    acc: u32,
    used: u32,
}

impl Forward {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            acc: 0,
            used: 0,
        }
    }

    fn bit(&mut self, bit: bool) {
        self.acc |= u32::from(bit) << self.used;
        self.used += 1;
        let capacity = if self.buf.last() == Some(&0xFF) { 7 } else { 8 };
        if self.used == capacity {
            self.buf.push(self.acc as u8);
            self.acc = 0;
            self.used = 0;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.used > 0 {
            self.buf.push(self.acc as u8);
        }
        if self.buf.last() == Some(&0xFF) {
            self.buf.push(0);
        }
        self.buf
    }
}

/// Bits in the order the magnitude refinement pass reads them (the segment holds them backwards): the byte after one
/// above 0x8F that is 0x7F in its low seven bits carries seven bits.
struct Reverse {
    buf: Vec<u8>,
    acc: u32,
    used: u32,
    after_high: bool,
}

impl Reverse {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            acc: 0,
            used: 0,
            after_high: true,
        }
    }

    fn bit(&mut self, bit: bool) {
        self.acc |= u32::from(bit) << self.used;
        self.used += 1;
        if self.after_high && self.used == 7 && self.acc == 0x7F || self.used == 8 {
            self.buf.push(self.acc as u8);
            self.after_high = self.acc > 0x8F;
            self.acc = 0;
            self.used = 0;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.used > 0 {
            self.buf.push(self.acc as u8);
        }
        self.buf
    }
}

fn cleanup_segment(w: usize, h: usize, at: &dyn Fn(usize, usize) -> u32) -> Vec<u8> {
    let at = |x: usize, y: usize| if y < h { at(x, y) } else { 0 };
    let mut coder = Coder {
        mel: Mel::new(),
        vlc: Vlc::new(),
        ms: MagSgn::new(),
    };
    let mut e_val = vec![0u8; w / 2 + 3];
    let mut cx_val = vec![0u8; w / 2 + 3];
    let (mut lep, mut lcxp) = (0usize, 0usize);

    let mut q = Quads::default();
    let mut c_q0 = 0;
    let mut x = 0;
    while x < w {
        q.add(0, at(x, 0));
        q.add(1, at(x, 1));
        if x + 1 < w {
            q.add(2, at(x + 1, 0));
            q.add(3, at(x + 1, 1));
        }
        let uq0 = q.e_qmax[0].max(1);
        let u_q0 = uq0 - 1;
        let mut u_q1 = 0;

        let eps0 = q.eps(0, u_q0);
        e_val[lep] = e_val[lep].max(q.e_q[1] as u8);
        lep += 1;
        e_val[lep] = q.e_q[3] as u8;
        cx_val[lcxp] |= ((q.rho[0] & 2) >> 1) as u8;
        lcxp += 1;
        cx_val[lcxp] = ((q.rho[0] & 8) >> 3) as u8;

        q.code_quad(0, &VLC_ENC0, c_q0, eps0, uq0, &mut coder);

        if x + 2 < w {
            q.add(4, at(x + 2, 0));
            q.add(5, at(x + 2, 1));
            if x + 3 < w {
                q.add(6, at(x + 3, 0));
                q.add(7, at(x + 3, 1));
            }
            let c_q1 = (q.rho[0] >> 1) | (q.rho[0] & 1);
            let uq1 = q.e_qmax[1].max(1);
            u_q1 = uq1 - 1;

            let eps1 = q.eps(1, u_q1);
            e_val[lep] = e_val[lep].max(q.e_q[5] as u8);
            lep += 1;
            e_val[lep] = q.e_q[7] as u8;
            cx_val[lcxp] |= ((q.rho[1] & 2) >> 1) as u8;
            lcxp += 1;
            cx_val[lcxp] = ((q.rho[1] & 8) >> 3) as u8;

            q.code_quad(1, &VLC_ENC0, c_q1, eps1, uq1, &mut coder);
        }

        if u_q0 > 0 && u_q1 > 0 {
            coder.mel.encode(u_q0.min(u_q1) > 2);
        }
        code_uvlc(&mut coder.vlc, u_q0, u_q1, true);

        c_q0 = (q.rho[1] >> 1) | (q.rho[1] & 1);
        q = Quads::default();
        x += 4;
    }
    e_val[lep + 1] = 0;

    let mut y = 2;
    while y < h {
        lep = 0;
        let mut max_e = i32::from(e_val[lep].max(e_val[lep + 1])) - 1;
        e_val[lep] = 0;
        lcxp = 0;
        c_q0 = i32::from(cx_val[lcxp]) + (i32::from(cx_val[lcxp + 1]) << 2);
        cx_val[lcxp] = 0;

        let mut x = 0;
        while x < w {
            q.add(0, at(x, y));
            q.add(1, at(x, y + 1));
            if x + 1 < w {
                q.add(2, at(x + 1, y));
                q.add(3, at(x + 1, y + 1));
            }
            let rho0 = q.rho[0];
            let mut kappa = if rho0 & (rho0 - 1) != 0 { max_e.max(1) } else { 1 };
            let uq0 = q.e_qmax[0].max(kappa);
            let u_q0 = uq0 - kappa;
            let mut u_q1 = 0;

            let eps0 = q.eps(0, u_q0);
            e_val[lep] = e_val[lep].max(q.e_q[1] as u8);
            lep += 1;
            max_e = i32::from(e_val[lep].max(e_val[lep + 1])) - 1;
            e_val[lep] = q.e_q[3] as u8;
            cx_val[lcxp] |= ((rho0 & 2) >> 1) as u8;
            lcxp += 1;
            let mut c_q1 = i32::from(cx_val[lcxp]) + (i32::from(cx_val[lcxp + 1]) << 2);
            cx_val[lcxp] = ((rho0 & 8) >> 3) as u8;

            q.code_quad(0, &VLC_ENC1, c_q0, eps0, uq0, &mut coder);

            if x + 2 < w {
                q.add(4, at(x + 2, y));
                q.add(5, at(x + 2, y + 1));
                if x + 3 < w {
                    q.add(6, at(x + 3, y));
                    q.add(7, at(x + 3, y + 1));
                }
                let rho1 = q.rho[1];
                kappa = if rho1 & (rho1 - 1) != 0 { max_e.max(1) } else { 1 };
                c_q1 |= ((rho0 & 4) >> 1) | ((rho0 & 8) >> 2);
                let uq1 = q.e_qmax[1].max(kappa);
                u_q1 = uq1 - kappa;

                let eps1 = q.eps(1, u_q1);
                e_val[lep] = e_val[lep].max(q.e_q[5] as u8);
                lep += 1;
                max_e = i32::from(e_val[lep].max(e_val[lep + 1])) - 1;
                e_val[lep] = q.e_q[7] as u8;
                cx_val[lcxp] |= ((rho1 & 2) >> 1) as u8;
                lcxp += 1;
                c_q0 = i32::from(cx_val[lcxp]) + (i32::from(cx_val[lcxp + 1]) << 2);
                cx_val[lcxp] = ((rho1 & 8) >> 3) as u8;

                q.code_quad(1, &VLC_ENC1, c_q1, eps1, uq1, &mut coder);
            }

            code_uvlc(&mut coder.vlc, u_q0, u_q1, false);

            c_q0 |= ((q.rho[1] & 4) >> 1) | ((q.rho[1] & 8) >> 2);
            q = Quads::default();
            x += 4;
        }
        y += 2;
    }

    let Coder {
        mut mel,
        mut vlc,
        mut ms,
    } = coder;
    terminate_mel_vlc(&mut mel, &mut vlc);
    ms.terminate();

    let num_bytes = mel.buf.len() + vlc.buf.len();
    let mut out = ms.buf;
    out.extend_from_slice(&mel.buf);
    out.extend(vlc.buf.iter().rev());
    let length = out.len();
    out[length - 1] = (num_bytes >> 4) as u8;
    out[length - 2] = (out[length - 2] & 0xF0) | (num_bytes & 0xF) as u8;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::j2k_own::ht_dec::decode_block_half;

    fn noise(state: &mut u32) -> u32 {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *state >> 16
    }

    #[test]
    fn refinement_passes_read_back_what_is_representable() {
        let mut state = 1;
        for round in 0..400 {
            let (w, h) = (1 + noise(&mut state) as usize % 64, 1 + noise(&mut state) as usize % 64);
            let spread = [2, 5, 40, 1000][round % 4];
            let values: Vec<i32> = (0..w * h)
                .map(|_| {
                    let r = noise(&mut state);
                    if r.is_multiple_of(3) {
                        0
                    } else {
                        (r >> 3) as i32 % spread - spread / 2
                    }
                })
                .collect();
            let Some((cleanup, refinement)) = encode_block_refined(&values, w, h) else {
                assert!(values.iter().all(|v| v.unsigned_abs() < 2));
                continue;
            };
            let decoded = decode_block_half(&[&cleanup, &refinement], w, h, 2, 3, false).unwrap();
            for (&c, &d) in values.iter().zip(&decoded) {
                if c.unsigned_abs() >= 2 || c == 0 {
                    assert_eq!(d, if c == 0 { 0 } else { 2 * c + c.signum() }, "round {round} {w}x{h}");
                } else {
                    assert!(d == 0 || d == 3 * c, "round {round} {w}x{h}");
                }
            }
        }
    }
}
