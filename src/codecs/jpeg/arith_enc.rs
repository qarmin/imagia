// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: licenses/libjpeg-turbo-LICENSE.md and licenses/libjpeg-IJG-README.txt, details in
// THIRD_PARTY.md. This port was changed (Rust, no libjpeg API) and is not endorsed by the original authors.

//! Sequential arithmetic entropy encoding (ITU-T T.81 annex D and F, libjpeg-turbo `jcarith.c`), default conditioning.

use super::arith::TABLE;
use super::enc::Stored;
use super::prog::coefficients;

struct Encoder {
    out: Vec<u8>,
    c: i64,
    a: i64,
    sc: u32,
    zc: u32,
    ct: i32,
    buffer: i32,
}

#[derive(Clone, Copy)]
enum Bin {
    Dc(usize, usize),
    Ac(usize, usize),
    Fixed,
}

struct Stats {
    dc: [[u8; 64]; 2],
    ac: [[u8; 256]; 2],
    fixed: u8,
}

impl Stats {
    fn get(&mut self, bin: Bin) -> &mut u8 {
        match bin {
            Bin::Dc(t, i) => &mut self.dc[t][i],
            Bin::Ac(t, i) => &mut self.ac[t][i],
            Bin::Fixed => &mut self.fixed,
        }
    }
}

impl Encoder {
    fn zeros(&mut self) {
        while self.zc > 0 {
            self.out.push(0);
            self.zc -= 1;
        }
    }

    fn overflow(&mut self) {
        if self.buffer >= 0 {
            self.zeros();
            self.out.push((self.buffer + 1) as u8);
            if self.buffer + 1 == 0xFF {
                self.out.push(0);
            }
        }
        self.zc += self.sc;
        self.sc = 0;
    }

    fn flush_stacked(&mut self) {
        if self.buffer == 0 {
            self.zc += 1;
        } else if self.buffer >= 0 {
            self.zeros();
            self.out.push(self.buffer as u8);
        }
        if self.sc > 0 {
            self.zeros();
            while self.sc > 0 {
                self.out.extend_from_slice(&[0xFF, 0]);
                self.sc -= 1;
            }
        }
    }

    fn encode(&mut self, stats: &mut Stats, bin: Bin, value: u8) {
        let state = *stats.get(bin);
        let (qe, nl, nm, sw) = TABLE[usize::from(state & 0x7F)];
        let (qe, nl) = (i64::from(qe), nl | (sw << 7));
        self.a -= qe;
        if value != state >> 7 {
            if self.a >= qe {
                self.c += self.a;
                self.a = qe;
            }
            *stats.get(bin) = (state & 0x80) ^ nl;
        } else {
            if self.a >= 0x8000 {
                return;
            }
            if self.a < qe {
                self.c += self.a;
                self.a = qe;
            }
            *stats.get(bin) = (state & 0x80) ^ nm;
        }
        loop {
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.ct == 0 {
                let temp = self.c >> 19;
                if temp > 0xFF {
                    self.overflow();
                    self.buffer = (temp & 0xFF) as i32;
                } else if temp == 0xFF {
                    self.sc += 1;
                } else {
                    self.flush_stacked();
                    self.buffer = (temp & 0xFF) as i32;
                }
                self.c &= 0x7FFFF;
                self.ct += 8;
            }
            if self.a >= 0x8000 {
                break;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        let temp = (self.a - 1 + self.c) & 0xFFFF_0000;
        self.c = if temp < self.c { temp + 0x8000 } else { temp };
        self.c <<= self.ct;
        if self.c & 0xF800_0000 != 0 {
            self.overflow();
        } else {
            self.flush_stacked();
        }
        if self.c & 0x7FF_F800 != 0 {
            self.zeros();
            let byte = ((self.c >> 19) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            if self.c & 0x7_F800 != 0 {
                let byte = ((self.c >> 11) & 0xFF) as u8;
                self.out.push(byte);
                if byte == 0xFF {
                    self.out.push(0);
                }
            }
        }
        self.out
    }
}

/// One interleaved (or single-component) sequential scan over the stashed blocks in coding order.
pub(super) fn encode_scan(stash: &[Stored]) -> Vec<u8> {
    let mut e = Encoder {
        out: Vec::new(),
        c: 0,
        a: 0x10000,
        sc: 0,
        zc: 0,
        ct: 11,
        buffer: -1,
    };
    let mut stats = Stats {
        dc: [[0; 64]; 2],
        ac: [[0; 256]; 2],
        fixed: 113,
    };
    let (mut last_dc, mut dc_context) = ([0i32; 3], [0usize; 3]);
    for b in stash {
        let block = coefficients(b);
        let (ci, t) = (usize::from(b.comp), usize::from(b.table));
        let mut v = i32::from(block[0]) - last_dc[ci];
        let mut st = dc_context[ci];
        if v == 0 {
            e.encode(&mut stats, Bin::Dc(t, st), 0);
            dc_context[ci] = 0;
        } else {
            last_dc[ci] = i32::from(block[0]);
            e.encode(&mut stats, Bin::Dc(t, st), 1);
            if v > 0 {
                e.encode(&mut stats, Bin::Dc(t, st + 1), 0);
                st += 2;
                dc_context[ci] = 4;
            } else {
                v = -v;
                e.encode(&mut stats, Bin::Dc(t, st + 1), 1);
                st += 3;
                dc_context[ci] = 8;
            }
            let mut m = 0;
            v -= 1;
            if v != 0 {
                e.encode(&mut stats, Bin::Dc(t, st), 1);
                m = 1;
                let mut v2 = v;
                st = 20;
                loop {
                    v2 >>= 1;
                    if v2 == 0 {
                        break;
                    }
                    e.encode(&mut stats, Bin::Dc(t, st), 1);
                    m <<= 1;
                    st += 1;
                }
            }
            e.encode(&mut stats, Bin::Dc(t, st), 0);
            // default conditioning: L = 0, U = 1
            if m < (1 << 0) >> 1 {
                dc_context[ci] = 0;
            } else if m > (1 << 1) >> 1 {
                dc_context[ci] += 8;
            }
            st += 14;
            loop {
                m >>= 1;
                if m == 0 {
                    break;
                }
                e.encode(&mut stats, Bin::Dc(t, st), u8::from(m & v != 0));
            }
        }

        let last = (1..64).rev().find(|&k| block[k] != 0).unwrap_or(0);
        let mut k = 1;
        while k <= last {
            let mut st = 3 * (k - 1);
            e.encode(&mut stats, Bin::Ac(t, st), 0);
            while block[k] == 0 {
                e.encode(&mut stats, Bin::Ac(t, st + 1), 0);
                st += 3;
                k += 1;
            }
            e.encode(&mut stats, Bin::Ac(t, st + 1), 1);
            let mut v = i32::from(block[k]);
            if v > 0 {
                e.encode(&mut stats, Bin::Fixed, 0);
            } else {
                v = -v;
                e.encode(&mut stats, Bin::Fixed, 1);
            }
            st += 2;
            let mut m = 0;
            v -= 1;
            if v != 0 {
                e.encode(&mut stats, Bin::Ac(t, st), 1);
                m = 1;
                let mut v2 = v >> 1;
                if v2 != 0 {
                    e.encode(&mut stats, Bin::Ac(t, st), 1);
                    m <<= 1;
                    st = if k <= 5 { 189 } else { 217 };
                    loop {
                        v2 >>= 1;
                        if v2 == 0 {
                            break;
                        }
                        e.encode(&mut stats, Bin::Ac(t, st), 1);
                        m <<= 1;
                        st += 1;
                    }
                }
            }
            e.encode(&mut stats, Bin::Ac(t, st), 0);
            st += 14;
            loop {
                m >>= 1;
                if m == 0 {
                    break;
                }
                e.encode(&mut stats, Bin::Ac(t, st), u8::from(m & v != 0));
            }
            k += 1;
        }
        if k <= 63 {
            e.encode(&mut stats, Bin::Ac(t, 3 * (k - 1)), 1);
        }
    }
    e.finish()
}
