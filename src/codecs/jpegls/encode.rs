use super::{
    CODEC,
    coder::{BitWriter, J, Params, Preset, Stats},
    corrupt,
};
use crate::{Error, Image, Result, prelude::*};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ilv {
    Line,
    Separate,
    Sample,
}

/// Optional stream features: restart interval in rows (0 = none), HP colour transform (0 = none), a mapping table
/// (empty = none) that every component refers to and the point transform (low bits dropped before coding).
#[derive(Clone, Default)]
pub(super) struct Extras {
    pub restart_rows: usize,
    pub hp_transform: u8,
    pub table: Vec<u16>,
    pub shift: u8,
}

struct Encoder {
    params: Params,
    stats: Stats,
    w: BitWriter,
    run_index: Vec<usize>,
}

impl Encoder {
    /// Contexts and run indices go back to their initial state at a restart marker.
    fn reset(&mut self) {
        self.stats = Stats::new(self.params.range);
        self.run_index.fill(0);
    }

    fn run_pixels(&mut self, run: usize, end_of_line: bool, comp: usize) {
        let mut run = run;
        while run >= 1 << J[self.run_index[comp]] {
            self.w.put(1, 1);
            run -= 1 << J[self.run_index[comp]];
            self.run_index[comp] = (self.run_index[comp] + 1).min(31);
        }
        if end_of_line {
            if run > 0 {
                self.w.put(1, 1);
            }
        } else {
            self.w.put(run as u32, J[self.run_index[comp]] + 1);
        }
    }

    fn interruption(&mut self, comp: usize, x: i32, ra: i32, rb: i32) -> i32 {
        let p = &self.params;
        let ri = usize::from(p.is_near(ra, rb));
        let (px, sign) = if ri == 0 {
            (rb, if ra > rb { -1 } else { 1 })
        } else {
            (ra, 1)
        };
        let err = p.modulo_range(p.quantize_error(sign * (x - px)));
        let rx = p.reconstruct(px, sign * err);
        let k = self.stats.run_k(ri);
        let map = self.stats.run_map(ri, err, k);
        let mapped = 2 * err.abs() - ri as i32 - i32::from(map);
        let limit = p.limit - J[self.run_index[comp]] - 1;
        self.w.golomb(mapped as u32, k, limit, p.qbpp);
        self.stats.update_run(ri, err, mapped, &self.params);
        if self.run_index[comp] > 0 {
            self.run_index[comp] -= 1;
        }
        rx
    }

    #[inline(always)]
    fn regular<const LL: bool>(&mut self, q: i32, x: i32, ra: i32, rb: i32, rc: i32) -> i32 {
        let p = &self.params;
        let sign = q >> 31;
        let ctx = ((q ^ sign) - sign) as usize;
        let reg = self.stats.regular[ctx];
        let px = (Params::med(ra, rb, rc) + ((reg.c ^ sign) - sign)).clamp(0, p.maxval);
        let diff = ((x - px) ^ sign) - sign;
        let err = if LL {
            p.modulo_range(diff)
        } else {
            p.modulo_range(p.quantize_error(diff))
        };
        let rx = if LL { x } else { p.reconstruct(px, (err ^ sign) - sign) };
        let k = self.stats.golomb_k(ctx);
        let special = i32::from((LL || p.near == 0) && k == 0 && 2 * reg.b <= -reg.n);
        let folded = err ^ -special;
        let mapped = (folded << 1) ^ (folded >> 31);
        self.w.golomb(mapped as u32, k, p.limit, p.qbpp);
        self.stats.update::<LL>(ctx, err, &self.params);
        rx
    }

    /// Run interruption sample of sample-interleaved scans: always the first run context, the run index is lowered
    /// once per triplet by the caller.
    fn interruption_sample(&mut self, x: i32, ra: i32, rb: i32) -> i32 {
        let p = &self.params;
        let sign = if ra > rb { -1 } else { 1 };
        let err = p.modulo_range(p.quantize_error(sign * (x - rb)));
        let rx = p.reconstruct(rb, sign * err);
        let k = self.stats.run_k(0);
        let map = self.stats.run_map(0, err, k);
        let mapped = 2 * err.abs() - i32::from(map);
        let limit = p.limit - J[self.run_index[0]] - 1;
        self.w.golomb(mapped as u32, k, limit, p.qbpp);
        self.stats.update_run(0, err, mapped, &self.params);
        rx
    }

    /// Three components coded together; `cur` and `prev` have one extra sample on each side.
    fn triplet_line<const LL: bool>(&mut self, src: [&[i32]; 3], prev: &[Vec<i32>], cur: &mut [Vec<i32>]) {
        let width = src[0].len();
        for c in 0..3 {
            cur[c][0] = prev[c][1];
        }
        let mut x = 0;
        while x < width {
            let mut qs = [0i32; 3];
            for c in 0..3 {
                let (ra, rb, rc, rd) = (cur[c][x], prev[c][x + 1], prev[c][x], prev[c][x + 2]);
                qs[c] = 81 * self.params.q(rd - rb) + 9 * self.params.q(rb - rc) + self.params.q(rc - ra);
            }
            if qs.iter().any(|&q| q != 0) {
                for c in 0..3 {
                    let (ra, rb, rc) = (cur[c][x], prev[c][x + 1], prev[c][x]);
                    cur[c][x + 1] = self.regular::<LL>(qs[c], src[c][x], ra, rb, rc);
                }
                x += 1;
                continue;
            }
            let ra = [cur[0][x], cur[1][x], cur[2][x]];
            let mut run = 0;
            while x + run < width && (0..3).all(|c| self.params.is_near(src[c][x + run], ra[c])) {
                for c in 0..3 {
                    cur[c][x + run + 1] = ra[c];
                }
                run += 1;
            }
            self.run_pixels(run, x + run == width, 0);
            x += run;
            if x < width {
                for c in 0..3 {
                    cur[c][x + 1] = self.interruption_sample(src[c][x], ra[c], prev[c][x + 1]);
                }
                if self.run_index[0] > 0 {
                    self.run_index[0] -= 1;
                }
                x += 1;
            }
        }
    }

    /// `cur` and `prev` have one extra sample on each side.
    fn line<const LL: bool>(&mut self, comp: usize, src: &[i32], prev: &[i32], cur: &mut [i32]) {
        let width = src.len();
        cur[0] = prev[1];
        let mut x = 0;
        while x < width {
            let mut ra = cur[x];
            let mut rb = prev[x + 1];
            let mut rc = prev[x];
            let mut q2 = self.params.q(rb - rc);
            loop {
                let rd = prev[x + 2];
                let q1 = self.params.q(rd - rb);
                let q = 81 * q1 + 9 * q2 + self.params.q(rc - ra);
                if q == 0 {
                    break;
                }
                let sample = self.regular::<LL>(q, src[x], ra, rb, rc);
                cur[x + 1] = sample;
                (ra, rc, rb, q2) = (sample, rb, rd, q1);
                x += 1;
                if x == width {
                    return;
                }
            }
            let mut run = 0;
            while x + run < width && self.params.is_near(src[x + run], ra) {
                cur[x + run + 1] = ra;
                run += 1;
            }
            self.run_pixels(run, x + run == width, comp);
            x += run;
            if x < width {
                cur[x + 1] = self.interruption(comp, src[x], ra, prev[x + 1]);
                x += 1;
            }
        }
    }
}

fn marker(out: &mut Vec<u8>, code: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, code]);
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
}

pub(super) fn encode(image: &Image, near: i32, ilv: Ilv, extras: &Extras) -> Result<Vec<u8>> {
    let (w, h, bits, nc) = (
        image.width() as usize,
        image.height() as usize,
        image.bits(),
        image.channels(),
    );
    if !(2..=16).contains(&bits) {
        return Err(Error::unsupported(CODEC, "precision outside 2 to 16 bits"));
    }
    if w == 0 || h == 0 {
        return Err(Error::unsupported(CODEC, "empty image"));
    }
    let oversize = w > 65535 || h > 65535;
    let shift = extras.shift;
    if shift != 0 && (shift >= bits - 1 || extras.hp_transform != 0 || !extras.table.is_empty()) {
        return Err(Error::unsupported(
            CODEC,
            "point transform must stay below bits - 1 and excludes HP transforms and mapping tables",
        ));
    }
    let maxval = (1i32 << (bits - shift)) - 1;
    let params = Params::new(Preset::default_for(maxval, near), near)
        .map_err(|_| Error::unsupported(CODEC, "near value out of range"))?;
    let mut planes: Vec<Vec<i32>> = vec![Vec::with_capacity(w * h); nc];
    match image.pixels() {
        crate::Pixels::U8(v) => {
            for (c, plane) in planes.iter_mut().enumerate() {
                plane.extend(v.iter().skip(c).step_by(nc).map(|&s| i32::from(s)));
            }
        }
        crate::Pixels::U16(v) => {
            for (c, plane) in planes.iter_mut().enumerate() {
                plane.extend(v.iter().skip(c).step_by(nc).map(|&s| i32::from(s)));
            }
        }
    }
    if shift != 0 {
        planes.iter_mut().flatten().for_each(|v| *v >>= shift);
    }
    if extras.restart_rows > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "restart interval above 65535 rows"));
    }
    if !extras.table.is_empty() {
        if extras.hp_transform != 0 || near != 0 {
            return Err(Error::unsupported(
                CODEC,
                "mapping tables need a lossless stream without HP transform",
            ));
        }
        if planes.iter().flatten().any(|&v| v as usize >= extras.table.len()) {
            return Err(Error::unsupported(CODEC, "sample outside the mapping table"));
        }
    }
    if extras.hp_transform != 0 {
        for i in 0..w * h {
            let [r, g, b] = super::hp_forward(
                planes[0][i],
                planes[1][i],
                planes[2][i],
                maxval + 1,
                extras.hp_transform,
            );
            planes[0][i] = r;
            planes[1][i] = g;
            planes[2][i] = b;
        }
    }
    let mut out = vec![0xFF, 0xD8];
    if extras.hp_transform != 0 {
        marker(&mut out, 0xE8, &[b'm', b'r', b'f', b'x', extras.hp_transform]);
    }
    let dri = (extras.restart_rows as u16).to_be_bytes();
    let mut sof = if oversize {
        vec![bits, 0, 0, 0, 0, nc as u8]
    } else {
        vec![bits, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, nc as u8]
    };
    for c in 0..nc {
        sof.extend_from_slice(&[c as u8 + 1, 0x11, 0]);
    }
    marker(&mut out, 0xF7, &sof);
    if oversize {
        // LSE type 4 with 4-byte sides, as CharLS writes it
        let mut lse = vec![4, 4];
        lse.extend_from_slice(&(h as u32).to_be_bytes());
        lse.extend_from_slice(&(w as u32).to_be_bytes());
        marker(&mut out, 0xF8, &lse);
    }
    let table_id = u8::from(!extras.table.is_empty());
    if !extras.table.is_empty() {
        let width = if extras.table.iter().all(|&v| v <= 0xFF) { 1 } else { 2 };
        let per_segment = 65530 / usize::from(width);
        for (i, chunk) in extras.table.chunks(per_segment).enumerate() {
            let mut lse = vec![if i == 0 { 2 } else { 3 }, 1, width];
            for &v in chunk {
                if width == 2 {
                    lse.push((v >> 8) as u8);
                }
                lse.push(v as u8);
            }
            marker(&mut out, 0xF8, &lse);
        }
    }
    if bits - shift > 12 {
        let p = Preset::default_for(maxval, near);
        let mut lse = vec![1];
        for v in [p.maxval, p.t1, p.t2, p.t3, p.reset] {
            lse.extend_from_slice(&(v as u16).to_be_bytes());
        }
        marker(&mut out, 0xF8, &lse);
    }
    if ilv == Ilv::Sample && nc != 3 {
        return Err(Error::unsupported(
            CODEC,
            "sample interleaving needs exactly three components",
        ));
    }
    if ilv == Ilv::Separate && nc > 1 {
        for (c, plane) in planes.iter().enumerate() {
            if extras.restart_rows != 0 {
                marker(&mut out, 0xDD, &dri);
            }
            marker(&mut out, 0xDA, &[1, c as u8 + 1, table_id, near as u8, 0, shift]);
            let mut enc = Encoder {
                stats: Stats::new(params.range),
                params: Params::new(Preset::default_for(maxval, near), near)?,
                w: BitWriter::new(),
                run_index: vec![0],
            };
            let mut prev = vec![0i32; w + 2];
            let mut cur = vec![0i32; w + 2];
            let mut scan = Vec::new();
            let mut restarts = 0u8;
            for y in 0..h {
                if extras.restart_rows != 0 && y > 0 && y % extras.restart_rows == 0 {
                    scan.extend_from_slice(&enc.w.take());
                    scan.extend_from_slice(&[0xFF, 0xD0 + restarts % 8]);
                    restarts = restarts.wrapping_add(1);
                    enc.reset();
                    prev.fill(0);
                }
                prev[w + 1] = prev[w];
                if enc.params.lossless() {
                    enc.line::<true>(0, &plane[y * w..(y + 1) * w], &prev, &mut cur);
                } else {
                    enc.line::<false>(0, &plane[y * w..(y + 1) * w], &prev, &mut cur);
                }
                core::mem::swap(&mut prev, &mut cur);
            }
            if enc.w.out.len() > u32::MAX as usize {
                return Err(corrupt("output too large"));
            }
            scan.extend_from_slice(&enc.w.finish());
            out.extend_from_slice(&scan);
        }
        out.extend_from_slice(&[0xFF, 0xD9]);
        return Ok(out);
    }
    let mut sos = vec![nc as u8];
    for c in 0..nc {
        sos.extend_from_slice(&[c as u8 + 1, table_id]);
    }
    sos.extend_from_slice(&[near as u8, if ilv == Ilv::Sample { 2 } else { u8::from(nc > 1) }, shift]);
    if extras.restart_rows != 0 {
        marker(&mut out, 0xDD, &dri);
    }
    marker(&mut out, 0xDA, &sos);
    let mut enc = Encoder {
        stats: Stats::new(params.range),
        params,
        w: BitWriter::new(),
        run_index: vec![0; nc],
    };
    let mut prev = vec![vec![0i32; w + 2]; nc];
    let mut cur = vec![vec![0i32; w + 2]; nc];
    let mut scan = Vec::new();
    let mut restarts = 0u8;
    for y in 0..h {
        if extras.restart_rows != 0 && y > 0 && y % extras.restart_rows == 0 {
            scan.extend_from_slice(&enc.w.take());
            scan.extend_from_slice(&[0xFF, 0xD0 + restarts % 8]);
            restarts = restarts.wrapping_add(1);
            enc.reset();
            for p in &mut prev {
                p.fill(0);
            }
        }
        if ilv == Ilv::Sample {
            for c in 0..3 {
                prev[c][w + 1] = prev[c][w];
            }
            let src = [0, 1, 2].map(|c| &planes[c][y * w..(y + 1) * w]);
            if enc.params.lossless() {
                enc.triplet_line::<true>(src, &prev, &mut cur);
            } else {
                enc.triplet_line::<false>(src, &prev, &mut cur);
            }
            core::mem::swap(&mut prev, &mut cur);
            continue;
        }
        for c in 0..nc {
            prev[c][w + 1] = prev[c][w];
            let src = &planes[c][y * w..(y + 1) * w];
            if enc.params.lossless() {
                enc.line::<true>(c, src, &prev[c], &mut cur[c]);
            } else {
                enc.line::<false>(c, src, &prev[c], &mut cur[c]);
            }
            core::mem::swap(&mut prev[c], &mut cur[c]);
        }
    }
    if enc.w.out.len() > u32::MAX as usize {
        return Err(corrupt("output too large"));
    }
    scan.extend_from_slice(&enc.w.finish());
    out.extend_from_slice(&scan);
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}
