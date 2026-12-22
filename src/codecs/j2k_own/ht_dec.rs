// Derived from OpenJPH (https://github.com/aous72/OpenJPH, BSD-2-Clause; copyright of Aous Naman, Kakadu Software and
// the University of New South Wales) through its Rust port htj2k. Text: LICENSE_THIRD_PARTY (openjph-LICENSE-BSD-2-Clause.txt), details in
// LICENSE_THIRD_PARTY. Rewritten and changed for this crate; not endorsed by the original authors.

//! High-throughput (HTJ2K, ITU-T T.814) code-block decoder: cleanup, significance propagation and magnitude refinement
//! passes for blocks of up to 4096 samples, scalar. A block holds a cleanup segment (MEL, VLC and `MagSgn` streams) and
//! optionally one segment with the two refinement passes.
//!
//! The cleanup pass of a block with `numbps` magnitude bit planes codes the planes `numbps - 1` and above (the
//! encoder of `OpenJPH` puts it at plane 0, so `numbps` is 1); the refinement passes code the plane below it. Internally
//! the samples sit in the 31-bit layout of `OpenJPH` with the cleanup plane at bit `p = numbps + 1`, one fractional bit
//! holds the reconstruction mid-point, and the result is shifted down by one bit to the convention of
//! `t1::decode_block_half`.
use super::ht_tables::{UVLC_TBL0, UVLC_TBL1, VLC_TBL0, VLC_TBL1};
use crate::prelude::*;

const MAX_SAMPLES: usize = 4096;

fn load_le_u32(data: &[u8], pos: usize) -> Option<u32> {
    let b = data.get(pos..pos + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// MEL run-length decoder over the start of the cleanup segment.
struct Mel<'a> {
    data: &'a [u8],
    pos: usize,
    tmp: u64,
    bits: i32,
    size: i32,
    unstuff: bool,
    k: i32,
    num_runs: i32,
    runs: u64,
}

impl<'a> Mel<'a> {
    fn new(data: &'a [u8], lcup: i32, scup: i32) -> Self {
        let mut m = Mel {
            data,
            pos: (lcup - scup) as usize,
            tmp: 0,
            bits: 0,
            size: scup - 1,
            unstuff: false,
            k: 0,
            num_runs: 0,
            runs: 0,
        };
        let num = 4 - (m.pos & 0x3) as i32;
        for _ in 0..num {
            let mut d: u64 = if m.size > 0 { u64::from(m.data[m.pos]) } else { 0xFF };
            if m.size == 1 {
                d |= 0xF;
            }
            if m.size > 0 {
                m.pos += 1;
            }
            m.size -= 1;
            let d_bits = 8 - i32::from(m.unstuff);
            m.tmp = (m.tmp << d_bits) | d;
            m.bits += d_bits;
            m.unstuff = (d & 0xFF) == 0xFF;
        }
        m.tmp <<= 64 - m.bits;
        m
    }

    fn read(&mut self) {
        if self.bits > 32 {
            return;
        }
        let mut val: u32 = 0xFFFF_FFFF;
        if self.size > 4 {
            val = load_le_u32(self.data, self.pos).unwrap_or(0xFFFF_FFFF);
            self.pos += 4;
            self.size -= 4;
        } else if self.size > 0 {
            let mut i = 0;
            while self.size > 1 {
                let v = u32::from(self.data[self.pos]);
                self.pos += 1;
                val = (val & !(0xFFu32 << i)) | (v << i);
                self.size -= 1;
                i += 8;
            }
            let v = u32::from(self.data[self.pos]) | 0xF;
            self.pos += 1;
            val = (val & !(0xFFu32 << i)) | (v << i);
            self.size -= 1;
        }

        let mut bits = 32 - i32::from(self.unstuff);
        let mut t = val & 0xFF;
        let mut unstuff = (val & 0xFF) == 0xFF;
        bits -= i32::from(unstuff);
        t <<= 8 - u32::from(unstuff);

        t |= (val >> 8) & 0xFF;
        unstuff = ((val >> 8) & 0xFF) == 0xFF;
        bits -= i32::from(unstuff);
        t <<= 8 - u32::from(unstuff);

        t |= (val >> 16) & 0xFF;
        unstuff = ((val >> 16) & 0xFF) == 0xFF;
        bits -= i32::from(unstuff);
        t <<= 8 - u32::from(unstuff);

        t |= (val >> 24) & 0xFF;
        self.unstuff = ((val >> 24) & 0xFF) == 0xFF;

        self.tmp |= u64::from(t) << (64 - bits - self.bits);
        self.bits += bits;
    }

    fn decode(&mut self) {
        const MEL_EXP: [i32; 13] = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5];
        if self.bits < 6 {
            self.read();
        }
        while self.bits >= 6 && self.num_runs < 8 {
            let eval = MEL_EXP[self.k as usize];
            let mut run: i32;
            if self.tmp & (1u64 << 63) != 0 {
                run = (1 << eval) - 1;
                self.k = (self.k + 1).min(12);
                self.tmp <<= 1;
                self.bits -= 1;
                run <<= 1;
            } else {
                run = (self.tmp >> (63 - eval)) as i32 & ((1 << eval) - 1);
                self.k = (self.k - 1).max(0);
                self.tmp <<= eval + 1;
                self.bits -= eval + 1;
                run = (run << 1) + 1;
            }
            let sh = self.num_runs * 7;
            self.runs &= !(0x3Fu64 << sh);
            self.runs |= (run as u64) << sh;
            self.num_runs += 1;
        }
    }

    fn get_run(&mut self) -> i32 {
        if self.num_runs == 0 {
            self.decode();
        }
        let t = (self.runs & 0x7F) as i32;
        self.runs >>= 7;
        self.num_runs -= 1;
        t
    }
}

/// Reader of a segment that grows backwards (VLC at the end of the cleanup segment, magnitude refinement bits at the
/// end of the refinement segment).
struct Rev<'a> {
    data: &'a [u8],
    pos: isize,
    tmp: u64,
    bits: u32,
    size: i32,
    unstuff: bool,
}

fn rev_unstuff4(val: u32, prev_unstuff: bool) -> (u32, u32, bool) {
    let mut tmp = val >> 24;
    let mut bits = 8 - u32::from(prev_unstuff && ((val >> 24) & 0x7F) == 0x7F);
    let mut unstuff = (val >> 24) > 0x8F;

    tmp |= ((val >> 16) & 0xFF) << bits;
    bits += 8 - u32::from(unstuff && ((val >> 16) & 0x7F) == 0x7F);
    unstuff = ((val >> 16) & 0xFF) > 0x8F;

    tmp |= ((val >> 8) & 0xFF) << bits;
    bits += 8 - u32::from(unstuff && ((val >> 8) & 0x7F) == 0x7F);
    unstuff = ((val >> 8) & 0xFF) > 0x8F;

    tmp |= (val & 0xFF) << bits;
    bits += 8 - u32::from(unstuff && (val & 0x7F) == 0x7F);
    unstuff = (val & 0xFF) > 0x8F;
    (tmp, bits, unstuff)
}

impl<'a> Rev<'a> {
    fn load4(&mut self) -> u32 {
        let mut val = 0u32;
        if self.size > 3 {
            val = load_le_u32(self.data, (self.pos - 3) as usize).unwrap_or(0);
            self.pos -= 4;
            self.size -= 4;
        } else if self.size > 0 {
            let mut i = 24;
            while self.size > 0 {
                let v = u32::from(self.data[self.pos as usize]);
                self.pos -= 1;
                val |= v << i;
                self.size -= 1;
                i -= 8;
            }
        }
        val
    }

    fn read(&mut self) {
        if self.bits > 32 {
            return;
        }
        let val = self.load4();
        let (tmp, bits, unstuff) = rev_unstuff4(val, self.unstuff);
        self.tmp |= u64::from(tmp) << self.bits;
        self.bits += bits;
        self.unstuff = unstuff;
    }

    fn new_vlc(data: &'a [u8], lcup: i32, scup: i32) -> Self {
        let mut r = Rev {
            data,
            pos: (lcup - 2) as isize,
            tmp: 0,
            bits: 0,
            size: scup - 2,
            unstuff: false,
        };
        let d = u32::from(r.data[r.pos as usize]);
        r.pos -= 1;
        r.tmp = u64::from(d >> 4);
        r.bits = 4 - u32::from((r.tmp & 7) == 7);
        r.unstuff = d >= 0x90;

        let num = 1 + (r.pos & 0x3) as i32;
        let tnum = num.min(r.size);
        for _ in 0..tnum {
            let d = u64::from(r.data[r.pos as usize]);
            r.pos -= 1;
            let d_bits = 8 - u32::from(r.unstuff && (d & 0x7F) == 0x7F);
            r.tmp |= d << r.bits;
            r.bits += d_bits;
            r.unstuff = d > 0x8F;
        }
        r.size -= tnum;
        r.read();
        r
    }

    fn new_mrp(data: &'a [u8], lcup: i32, len2: i32) -> Self {
        let mut r = Rev {
            data,
            pos: (lcup + len2 - 1) as isize,
            tmp: 0,
            bits: 0,
            size: len2,
            unstuff: true,
        };
        let num = 1 + (r.pos & 0x3) as i32;
        for _ in 0..num {
            let d: u64 = if r.size > 0 {
                let v = u64::from(r.data[r.pos as usize]);
                r.pos -= 1;
                v
            } else {
                0
            };
            r.size -= 1;
            let d_bits = 8 - u32::from(r.unstuff && (d & 0x7F) == 0x7F);
            r.tmp |= d << r.bits;
            r.bits += d_bits;
            r.unstuff = d > 0x8F;
        }
        r.read();
        r
    }

    fn fetch(&mut self) -> u32 {
        if self.bits < 32 {
            self.read();
            if self.bits < 32 {
                self.read();
            }
        }
        self.tmp as u32
    }

    fn advance(&mut self, num_bits: u32) -> u64 {
        self.tmp = self.tmp.wrapping_shr(num_bits);
        self.bits = self.bits.wrapping_sub(num_bits);
        self.tmp
    }
}

/// Reader of a segment that grows forwards (`MagSgn`, significance propagation); `FILL` is fed once it is exhausted.
struct Frwd<'a, const FILL: u8> {
    data: &'a [u8],
    pos: usize,
    tmp: u64,
    bits: u32,
    unstuff: u32,
    size: i32,
}

impl<'a, const FILL: u8> Frwd<'a, FILL> {
    fn read(&mut self) {
        let fill: u32 = if FILL != 0 { 0xFFFF_FFFF } else { 0 };
        let mut val: u32;
        if self.size > 3 {
            val = load_le_u32(self.data, self.pos).unwrap_or(fill);
            self.pos += 4;
            self.size -= 4;
        } else if self.size > 0 {
            let mut i = 0;
            val = fill;
            while self.size > 0 {
                let v = u32::from(self.data[self.pos]);
                self.pos += 1;
                val = (val & !(0xFFu32 << i)) | (v << i);
                self.size -= 1;
                i += 8;
            }
        } else {
            val = fill;
        }

        let mut bits = 8 - self.unstuff;
        let mut t = val & 0xFF;
        let mut unstuff = u32::from((val & 0xFF) == 0xFF);

        t |= ((val >> 8) & 0xFF) << bits;
        bits += 8 - unstuff;
        unstuff = u32::from(((val >> 8) & 0xFF) == 0xFF);

        t |= ((val >> 16) & 0xFF) << bits;
        bits += 8 - unstuff;
        unstuff = u32::from(((val >> 16) & 0xFF) == 0xFF);

        t |= ((val >> 24) & 0xFF) << bits;
        bits += 8 - unstuff;
        self.unstuff = u32::from(((val >> 24) & 0xFF) == 0xFF);

        self.tmp |= u64::from(t) << self.bits;
        self.bits += bits;
    }

    fn new(data: &'a [u8], pos: usize, size: i32) -> Self {
        let mut f = Frwd {
            data,
            pos,
            tmp: 0,
            bits: 0,
            unstuff: 0,
            size,
        };
        let num = 4 - (f.pos & 0x3);
        for _ in 0..num {
            let d: u64 = if f.size > 0 {
                let v = u64::from(f.data[f.pos]);
                f.pos += 1;
                v
            } else {
                u64::from(FILL)
            };
            f.size -= 1;
            f.tmp |= d << f.bits;
            f.bits += 8 - f.unstuff;
            f.unstuff = u32::from((d & 0xFF) == 0xFF);
        }
        f.read();
        f
    }

    fn advance(&mut self, num_bits: u32) {
        self.tmp = self.tmp.wrapping_shr(num_bits);
        self.bits = self.bits.wrapping_sub(num_bits);
    }

    fn fetch(&mut self) -> u32 {
        if self.bits < 32 {
            self.read();
            if self.bits < 32 {
                self.read();
            }
        }
        self.tmp as u32
    }
}

/// The decoded samples (sign in bit 31) with room for the writes the row-pair structure makes below and to the right
/// of the block.
struct Samples {
    data: Vec<u32>,
    stride: usize,
}

impl Samples {
    fn put(&mut self, at: usize, value: u32) {
        if let Some(d) = self.data.get_mut(at) {
            *d = value;
        }
    }

    fn xor(&mut self, at: usize, value: u32) {
        if let Some(d) = self.data.get_mut(at) {
            *d ^= value;
        }
    }
}

/// One `MagSgn` sample of a quad: `(value, v_n)`; `v_n` is 0 for an insignificant sample.
fn magsgn_sample(ms: &mut Frwd<'_, 0xFF>, inf: u32, bit: u32, u_q: u32, p: u32) -> (u32, u32) {
    if inf & (1 << (4 + bit)) == 0 {
        return (0, 0);
    }
    let ms_val = ms.fetch();
    let m_n = u_q - ((inf >> (12 + bit)) & 1);
    ms.advance(m_n);
    let mut val = ms_val << 31;
    let mut v_n = ms_val & ((1u32 << m_n) - 1);
    v_n |= ((inf >> (8 + bit)) & 1) << m_n;
    v_n |= 1;
    val |= (v_n + 2) << (p - 1);
    (val, v_n)
}

/// Step 1 of the cleanup pass: the MEL and VLC streams give `inf` and `u_q` of every quad into `scratch`.
fn decode_vlc_mel(scratch: &mut [u16], data: &[u8], lcup: i32, scup: i32, width: usize, height: usize, sstr: usize) {
    let mut mel = Mel::new(data, lcup, scup);
    let mut vlc = Rev::new_vlc(data, lcup, scup);

    let mut run = mel.get_run();
    let mut c_q: u32 = 0;
    let mut sp = 0usize;
    let mut x = 0usize;
    while x < width {
        let mut vlc_val = vlc.fetch();
        let mut t0 = VLC_TBL0[(c_q + (vlc_val & 0x7F)) as usize];
        if c_q == 0 {
            run -= 2;
            t0 = if run == -1 { t0 } else { 0 };
            if run < 0 {
                run = mel.get_run();
            }
        }
        scratch[sp] = t0;
        x += 2;

        c_q = ((u32::from(t0) & 0x10) << 3) | ((u32::from(t0) & 0xE0) << 2);
        vlc_val = vlc.advance(u32::from(t0) & 0x7) as u32;

        let mut t1 = VLC_TBL0[(c_q + (vlc_val & 0x7F)) as usize];
        if c_q == 0 && x < width {
            run -= 2;
            t1 = if run == -1 { t1 } else { 0 };
            if run < 0 {
                run = mel.get_run();
            }
        }
        t1 = if x < width { t1 } else { 0 };
        scratch[sp + 2] = t1;
        x += 2;

        c_q = ((u32::from(t1) & 0x10) << 3) | ((u32::from(t1) & 0xE0) << 2);
        vlc_val = vlc.advance(u32::from(t1) & 0x7) as u32;

        let mut uvlc_mode = ((u32::from(t0) & 0x8) << 3) | ((u32::from(t1) & 0x8) << 4);
        if uvlc_mode == 0xC0 {
            run -= 2;
            uvlc_mode += if run == -1 { 0x40 } else { 0 };
            if run < 0 {
                run = mel.get_run();
            }
        }
        let mut uvlc_entry = u32::from(UVLC_TBL0[(uvlc_mode + (vlc_val & 0x3F)) as usize]);
        vlc_val = vlc.advance(uvlc_entry & 0x7) as u32;
        uvlc_entry >>= 3;
        let mut len = uvlc_entry & 0xF;
        let tmp = vlc_val & ((1u32 << len) - 1);
        vlc.advance(len);
        uvlc_entry >>= 4;
        len = uvlc_entry & 0x7;
        uvlc_entry >>= 3;
        scratch[sp + 1] = (1 + (uvlc_entry & 7) + (tmp & !(0xFFu32 << len))) as u16;
        scratch[sp + 3] = (1 + (uvlc_entry >> 3) + (tmp >> len)) as u16;
        sp += 4;
    }
    scratch[sp] = 0;
    scratch[sp + 1] = 0;

    let mut y = 2usize;
    while y < height {
        c_q = 0;
        let mut sp = (y >> 1) * sstr;
        let mut x = 0usize;
        while x < width {
            c_q |= (u32::from(scratch[sp - sstr]) & 0xA0) << 2;
            c_q |= (u32::from(scratch[sp + 2 - sstr]) & 0x20) << 4;

            let mut vlc_val = vlc.fetch();
            let mut t0 = VLC_TBL1[(c_q + (vlc_val & 0x7F)) as usize];
            if c_q == 0 {
                run -= 2;
                t0 = if run == -1 { t0 } else { 0 };
                if run < 0 {
                    run = mel.get_run();
                }
            }
            scratch[sp] = t0;
            x += 2;

            c_q = ((u32::from(t0) & 0x40) << 2) | ((u32::from(t0) & 0x80) << 1);
            c_q |= u32::from(scratch[sp - sstr]) & 0x80;
            c_q |= (u32::from(scratch[sp + 2 - sstr]) & 0xA0) << 2;
            c_q |= (u32::from(scratch[sp + 4 - sstr]) & 0x20) << 4;

            vlc_val = vlc.advance(u32::from(t0) & 0x7) as u32;

            let mut t1 = VLC_TBL1[(c_q + (vlc_val & 0x7F)) as usize];
            if c_q == 0 && x < width {
                run -= 2;
                t1 = if run == -1 { t1 } else { 0 };
                if run < 0 {
                    run = mel.get_run();
                }
            }
            t1 = if x < width { t1 } else { 0 };
            scratch[sp + 2] = t1;
            x += 2;

            c_q = ((u32::from(t1) & 0x40) << 2) | ((u32::from(t1) & 0x80) << 1);
            c_q |= u32::from(scratch[sp + 2 - sstr]) & 0x80;

            vlc_val = vlc.advance(u32::from(t1) & 0x7) as u32;

            let uvlc_mode = ((u32::from(t0) & 0x8) << 3) | ((u32::from(t1) & 0x8) << 4);
            let mut uvlc_entry = u32::from(UVLC_TBL1[(uvlc_mode + (vlc_val & 0x3F)) as usize]);
            vlc_val = vlc.advance(uvlc_entry & 0x7) as u32;
            uvlc_entry >>= 3;
            let mut len = uvlc_entry & 0xF;
            let tmp = vlc_val & ((1u32 << len) - 1);
            vlc.advance(len);
            uvlc_entry >>= 4;
            len = uvlc_entry & 0x7;
            uvlc_entry >>= 3;
            scratch[sp + 1] = ((uvlc_entry & 7) + (tmp & !(0xFFu32 << len))) as u16;
            scratch[sp + 3] = ((uvlc_entry >> 3) + (tmp >> len)) as u16;
            sp += 4;
        }
        scratch[sp] = 0;
        scratch[sp + 1] = 0;
        y += 2;
    }
}

/// Step 2 of the cleanup pass: the `MagSgn` stream gives the samples. `None` when a quad needs more bits than fit.
fn decode_magsgn(
    scratch: &[u16],
    data: &[u8],
    dec: &mut Samples,
    lcup: i32,
    scup: i32,
    width: usize,
    height: usize,
    p: u32,
    sstr: usize,
) -> Option<()> {
    let mut magsgn = Frwd::<0xFF>::new(data, 0, lcup - scup);
    let mut v_n_scratch = vec![0u32; width / 2 + 8];
    let max_u = 32 - p;
    let mut y = 0usize;
    while y == 0 || y < height {
        let initial = y == 0;
        let mut sp = (y >> 1) * sstr;
        let mut vp = 0usize;
        let mut xi = 0usize;
        let mut prev_v_n = 0u32;
        let row = y * dec.stride;
        let mut x = 0usize;
        while x < width {
            let inf = u32::from(scratch[sp]);
            let u_q = u32::from(scratch[sp + 1]);
            let big_u_q = if initial {
                u_q
            } else {
                let mut gamma = inf & 0xF0;
                gamma &= gamma.wrapping_sub(0x10);
                let emax = v_n_scratch[vp] | v_n_scratch[vp + 1];
                let emax = (emax | 2).ilog2();
                u_q + if gamma != 0 { emax } else { 1 }
            };
            if big_u_q > max_u {
                return None;
            }

            let (val, _) = magsgn_sample(&mut magsgn, inf, 0, big_u_q, p);
            dec.put(row + xi, val);
            let (val, v_n) = magsgn_sample(&mut magsgn, inf, 1, big_u_q, p);
            dec.put(row + dec.stride + xi, val);
            v_n_scratch[vp] = prev_v_n | v_n;
            prev_v_n = 0;
            xi += 1;
            x += 1;
            if x >= width {
                vp += 1;
                break;
            }

            let (val, _) = magsgn_sample(&mut magsgn, inf, 2, big_u_q, p);
            dec.put(row + xi, val);
            let (val, v_n) = magsgn_sample(&mut magsgn, inf, 3, big_u_q, p);
            dec.put(row + dec.stride + xi, val);
            prev_v_n = v_n;
            xi += 1;
            x += 1;
            sp += 2;
            vp += 1;
        }
        v_n_scratch[vp] = prev_v_n;
        y += 2;
    }
    Some(())
}

/// Turns the quad significance of the cleanup pass into column significance (4 rows per entry), in place; returns the
/// stride of the result.
fn sigma_from_quads(scratch: &mut [u16], width: usize, height: usize, sstr: usize) -> usize {
    let mstr = (((width + 3) >> 2) + 2 + 7) & !7;
    let mut y = 0usize;
    while y < height {
        let mut sp = (y >> 1) * sstr;
        let mut dp = (y >> 2) * mstr;
        let mut x = 0usize;
        while x < width {
            let s0 = u32::from(scratch[sp]);
            let s2 = u32::from(scratch[sp + 2]);
            let s0n = u32::from(scratch[sp + sstr]);
            let s2n = u32::from(scratch[sp + 2 + sstr]);
            let mut t0 = ((s0 & 0x30) >> 4) | ((s0 & 0xC0) >> 2);
            t0 |= ((s2 & 0x30) << 4) | ((s2 & 0xC0) << 6);
            let mut t1 = ((s0n & 0x30) >> 2) | (s0n & 0xC0);
            t1 |= ((s2n & 0x30) << 6) | ((s2n & 0xC0) << 8);
            scratch[dp] = (t0 | t1) as u16;
            x += 4;
            sp += 4;
            dp += 1;
        }
        scratch[dp] = 0;
        y += 4;
    }
    let mut dp = (y >> 2) * mstr;
    let mut x = 0usize;
    while x < width {
        scratch[dp] = 0;
        x += 4;
        dp += 1;
    }
    scratch[dp] = 0;
    mstr
}

/// Significance propagation pass.
fn significance_propagation(
    sigma: &[u16],
    data: &[u8],
    dec: &mut Samples,
    lengths1: i32,
    lengths2: i32,
    width: usize,
    height: usize,
    mstr: usize,
    p: u32,
    stripe_causal: bool,
) {
    let stride = dec.stride;
    let mut prev_row_sig = vec![0u16; width / 4 + 8];
    let mut sigprop = Frwd::<0>::new(data, lengths1 as usize, lengths2);

    let mut y = 0usize;
    while y < height {
        let mut pattern: u32 = 0xFFFF;
        if height - y < 4 {
            pattern = 0x7777;
            if height - y < 3 {
                pattern = 0x3333;
                if height - y < 2 {
                    pattern = 0x1111;
                }
            }
        }

        let mut prev: u32 = 0;
        let mut prev_sig = 0usize;
        let mut cur_sig = (y >> 2) * mstr;
        let dpp = y * stride;
        let mut x = 0usize;
        while x < width {
            let s = (x as i32 + 4 - width as i32).max(0);
            pattern >>= s * 4;

            let ps = u32::from(prev_row_sig[prev_sig]) | (u32::from(prev_row_sig[prev_sig + 1]) << 16);
            let ns = u32::from(sigma[cur_sig + mstr]) | (u32::from(sigma[cur_sig + mstr + 1]) << 16);
            let mut u = (ps & 0x8888_8888) >> 3;
            if !stripe_causal {
                u |= (ns & 0x1111_1111) << 3;
            }

            let cs = u32::from(sigma[cur_sig]) | (u32::from(sigma[cur_sig + 1]) << 16);
            let mut mbr = cs;
            mbr |= (cs & 0x7777_7777) << 1;
            mbr |= (cs & 0xEEEE_EEEE) >> 1;
            mbr |= u;
            let t = mbr;
            mbr |= t << 4;
            mbr |= t >> 4;
            mbr |= prev >> 12;

            mbr &= pattern;
            mbr &= !cs;

            let mut new_sig = mbr;
            if new_sig != 0 {
                let mut cwd = sigprop.fetch();
                let mut cnt = 0u32;
                let mut col_mask = 0xFu32;
                let inv_sig = !cs & pattern;
                let mut i = 0;
                while i < 16 {
                    if (col_mask & new_sig) != 0 {
                        let mut sample_mask = 0x1111u32 & col_mask;
                        for neighbours in [0x33u32, 0x76, 0xEC, 0xC8] {
                            if new_sig & sample_mask != 0 {
                                new_sig &= !sample_mask;
                                if cwd & 1 != 0 {
                                    new_sig |= (neighbours << i) & inv_sig;
                                }
                                cwd >>= 1;
                                cnt += 1;
                            }
                            sample_mask <<= 1;
                        }
                    }
                    i += 4;
                    col_mask <<= 4;
                }

                if new_sig != 0 {
                    let val = 3u32 << (p - 2);
                    col_mask = 0xF;
                    for column in 0..4 {
                        let dp = dpp + x + column;
                        if (col_mask & new_sig) != 0 {
                            let mut sample_mask = 0x1111u32 & col_mask;
                            for row in 0..4 {
                                if new_sig & sample_mask != 0 {
                                    dec.put(dp + row * stride, (cwd << 31) | val);
                                    cwd >>= 1;
                                    cnt += 1;
                                }
                                sample_mask += sample_mask;
                            }
                        }
                        col_mask <<= 4;
                    }
                }
                sigprop.advance(cnt);
            }

            new_sig |= cs;
            prev_row_sig[prev_sig] = new_sig as u16;

            let t = new_sig;
            new_sig |= (t & 0x7777) << 1;
            new_sig |= (t & 0xEEEE) >> 1;
            prev = new_sig | u;
            prev &= 0xF000;

            x += 4;
            cur_sig += 1;
            prev_sig += 1;
        }
        y += 4;
    }
}

/// Magnitude refinement pass.
fn magnitude_refinement(
    sigma: &[u16],
    data: &[u8],
    dec: &mut Samples,
    lengths1: i32,
    lengths2: i32,
    width: usize,
    height: usize,
    mstr: usize,
    p: u32,
) {
    let stride = dec.stride;
    let mut magref = Rev::new_mrp(data, lengths1, lengths2);
    let half = 1u32 << (p - 2);
    let mut y = 0usize;
    while y < height {
        let mut cur_sig = (y >> 2) * mstr;
        let dpp = y * stride;
        let mut i = 0usize;
        while i < width {
            let mut cwd = magref.fetch();
            let sig = u32::from(sigma[cur_sig]) | (u32::from(sigma[cur_sig + 1]) << 16);
            let mut col_mask = 0xFu32;
            if sig != 0 {
                for j in 0..8usize {
                    if sig & col_mask != 0 {
                        let mut dp = dpp + i + j;
                        let mut sample_mask = 0x1111_1111u32 & col_mask;
                        for _ in 0..4 {
                            if sig & sample_mask != 0 {
                                let sym = ((1 - (cwd & 1)) << (p - 1)) | half;
                                dec.xor(dp, sym);
                                cwd >>= 1;
                            }
                            sample_mask = sample_mask.wrapping_add(sample_mask);
                            dp += stride;
                        }
                    }
                    col_mask <<= 4;
                }
            }
            magref.advance(sig.count_ones());
            i += 8;
            cur_sig += 2;
        }
        y += 4;
    }
}

/// Decodes a `w` x `h` HT code-block of `numbps` magnitude bit planes from `passes` coding passes (1 cleanup, 2 with
/// significance propagation, 3 with magnitude refinement). `segments[0]` is the cleanup segment, `segments[1]` the one
/// with the refinement passes. The result is row-major, signed, with every value doubled and half a unit of its last
/// decoded bit plane added (like `t1::decode_block_half`). `None` for corrupt data and unsupported parameters.
pub fn decode_block_half(
    segments: &[&[u8]],
    w: usize,
    h: usize,
    numbps: u32,
    mut passes: u32,
    stripe_causal: bool,
) -> Option<Vec<i32>> {
    if w == 0
        || h == 0
        || w > 1024
        || h > 1024
        || w * h > MAX_SAMPLES
        || !(1..=29).contains(&numbps)
        || passes == 0
        || passes > 3
    {
        return None;
    }
    let cleanup = *segments.first()?;
    let refinement: &[u8] = segments.get(1).copied().unwrap_or(&[]);
    if passes > 1 && refinement.is_empty() {
        passes = 1;
    }
    if cleanup.len() < 2 {
        return None;
    }
    let (lcup, lengths2) = (cleanup.len() as i32, refinement.len() as i32);
    let scup = (i32::from(cleanup[cleanup.len() - 1]) << 4) + (i32::from(cleanup[cleanup.len() - 2]) & 0xF);
    if scup < 2 || scup > lcup || scup > 4079 {
        return None;
    }
    let mut data = Vec::with_capacity(cleanup.len() + refinement.len());
    data.extend_from_slice(cleanup);
    data.extend_from_slice(refinement);

    let p = numbps + 1;
    let sstr = (w + 2 + 7) & !7;
    let mstr = (((w + 3) >> 2) + 2 + 7) & !7;
    let mut scratch = vec![0u16; (sstr * (h / 2 + 3)).max(mstr * (h / 4 + 3)) + 16];
    let mut dec = Samples {
        stride: w + 8,
        data: vec![0; (w + 8) * (h + 5) + 8],
    };

    decode_vlc_mel(&mut scratch, &data, lcup, scup, w, h, sstr);
    decode_magsgn(&scratch, &data, &mut dec, lcup, scup, w, h, p, sstr)?;
    if passes > 1 {
        let mstr = sigma_from_quads(&mut scratch, w, h, sstr);
        significance_propagation(&scratch, &data, &mut dec, lcup, lengths2, w, h, mstr, p, stripe_causal);
        if passes > 2 {
            magnitude_refinement(&scratch, &data, &mut dec, lcup, lengths2, w, h, mstr, p);
        }
    }

    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for &v in &dec.data[y * dec.stride..y * dec.stride + w] {
            let magnitude = ((v & 0x7FFF_FFFF) >> 1) as i32;
            out.push(if v >> 31 != 0 { -magnitude } else { magnitude });
        }
    }
    Some(out)
}
