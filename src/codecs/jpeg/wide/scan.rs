//! The entropy coded scans of the wide decoder: Huffman or arithmetic, sequential or progressive. With `partial` a scan that
//! breaks keeps what came before and continues at the next restart marker.

use super::{Frame, corrupt};
use crate::{
    Result,
    codecs::jpeg::{
        arith::{self, Conditioning},
        enc::NATURAL_ORDER,
    },
    prelude::*,
};

#[derive(Clone, Default)]
pub(super) struct Table {
    mincode: [i32; 17],
    maxcode: [i32; 18],
    valptr: [usize; 17],
    values: Vec<u8>,
}

impl Table {
    pub fn new(counts: &[u8], values: &[u8]) -> Result<Self> {
        let mut t = Self {
            values: values.to_vec(),
            ..Self::default()
        };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16 {
            t.valptr[len] = k;
            t.mincode[len] = code;
            code += i32::from(counts[len - 1]);
            k += usize::from(counts[len - 1]);
            if i32::from(counts[len - 1]) > 0 && code > 1 << len {
                return Err(corrupt("oversubscribed Huffman table"));
            }
            t.maxcode[len] = if counts[len - 1] > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        t.maxcode[17] = i32::MAX;
        if k > values.len() {
            return Err(corrupt("short Huffman table").with_kind(crate::ErrorKind::Truncated));
        }
        Ok(t)
    }
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u32,
    count: u32,
    /// Zeros were read in place of data that a marker cut short.
    starved: bool,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<u32> {
        if self.count == 0 {
            let b = *self
                .data
                .get(self.pos)
                .ok_or_else(|| corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated))?;
            self.pos += 1;
            if b == 0xFF {
                if self.data.get(self.pos) == Some(&0) {
                    self.pos += 1;
                } else {
                    // a marker inside the entropy data: feed zeros like libjpeg
                    self.pos -= 1;
                    self.starved = true;
                    self.acc = 0;
                    self.count = 8;
                    return Ok(self.bit_from_acc());
                }
            }
            self.acc = u32::from(b);
            self.count = 8;
        }
        Ok(self.bit_from_acc())
    }

    fn bit_from_acc(&mut self) -> u32 {
        self.count -= 1;
        (self.acc >> self.count) & 1
    }

    fn receive(&mut self, n: u32) -> Result<i32> {
        let mut v = 0i32;
        for _ in 0..n {
            v = (v << 1) | self.bit()? as i32;
        }
        Ok(v)
    }

    fn symbol(&mut self, t: &Table) -> Result<u8> {
        let mut code = 0i32;
        for len in 1..=16usize {
            code = (code << 1) | self.bit()? as i32;
            if t.maxcode[len] >= 0 && code <= t.maxcode[len] && code >= t.mincode[len] {
                let at = t.valptr[len] + (code - t.mincode[len]) as usize;
                return t.values.get(at).copied().ok_or_else(|| corrupt("bad Huffman code"));
            }
        }
        Err(corrupt("bad Huffman code"))
    }

    fn restart(&mut self) -> Result<()> {
        self.count = 0;
        let marker = self
            .data
            .get(self.pos..self.pos + 2)
            .ok_or_else(|| corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated))?;
        if marker[0] != 0xFF || !(0xD0..=0xD7).contains(&marker[1]) {
            return Err(corrupt("missing restart marker"));
        }
        self.pos += 2;
        Ok(())
    }
}

fn extend(v: i32, s: u32) -> i32 {
    if s == 0 || v >= 1 << (s - 1) {
        v
    } else {
        v - (1 << s) + 1
    }
}

#[derive(Clone, Copy)]
struct Pass {
    ss: usize,
    se: usize,
    ah: u32,
    al: u32,
    progressive: bool,
}

impl Pass {
    fn dc(self) -> bool {
        self.progressive && self.ss == 0
    }
}

struct Huffman<'a> {
    bits: Bits<'a>,
    eob_run: u32,
}

impl<'a> Huffman<'a> {
    fn new(data: &'a [u8], start: usize) -> Self {
        Self {
            bits: Bits {
                data,
                pos: start,
                acc: 0,
                count: 0,
                starved: false,
            },
            eob_run: 0,
        }
    }

    fn block(
        &mut self,
        pass: Pass,
        block: &mut [i32],
        pred: &mut i32,
        tables: (Option<&Table>, Option<&Table>),
    ) -> Result<()> {
        let missing = |what| corrupt(what);
        if !pass.progressive {
            let (dc_table, ac_table) = (
                tables.0.ok_or_else(|| missing("missing DC table"))?,
                tables.1.ok_or_else(|| missing("missing AC table"))?,
            );
            let s = u32::from(self.bits.symbol(dc_table)?);
            if s > 16 {
                return Err(corrupt("bad DC size"));
            }
            *pred = pred.wrapping_add(extend(self.bits.receive(s)?, s));
            block[0] = *pred;
            return self.ac_first(block, ac_table, 1, 63, 0);
        }
        if pass.dc() {
            if pass.ah == 0 {
                let dc_table = tables.0.ok_or_else(|| missing("missing DC table"))?;
                let s = u32::from(self.bits.symbol(dc_table)?);
                if s > 16 {
                    return Err(corrupt("bad DC size"));
                }
                *pred = pred.wrapping_add(extend(self.bits.receive(s)?, s));
                block[0] = *pred << pass.al;
            } else if self.bits.bit()? != 0 {
                block[0] |= 1 << pass.al;
            }
            return Ok(());
        }
        let ac_table = tables.1.ok_or_else(|| missing("missing AC table"))?;
        if pass.ah == 0 {
            self.ac_first(block, ac_table, pass.ss, pass.se, pass.al)
        } else {
            self.ac_refine(block, ac_table, pass)
        }
    }

    fn eob_run_length(&mut self, r: u32) -> Result<u32> {
        let extra = if r > 0 { self.bits.receive(r)? as u32 } else { 0 };
        Ok((1 << r) + extra)
    }

    fn ac_first(&mut self, block: &mut [i32], table: &Table, ss: usize, se: usize, al: u32) -> Result<()> {
        if self.eob_run > 0 {
            self.eob_run -= 1;
            return Ok(());
        }
        let mut k = ss;
        while k <= se {
            let rs = self.bits.symbol(table)?;
            let (run, size) = (usize::from(rs >> 4), u32::from(rs & 15));
            if size != 0 {
                k += run;
                if k > se {
                    return Err(corrupt("AC index past the block"));
                }
                block[NATURAL_ORDER[k]] = extend(self.bits.receive(size)?, size) << al;
            } else if run == 15 {
                k += 15;
            } else {
                self.eob_run = self.eob_run_length(run as u32)? - 1;
                break;
            }
            k += 1;
        }
        Ok(())
    }

    fn ac_refine(&mut self, block: &mut [i32], table: &Table, pass: Pass) -> Result<()> {
        let (p1, m1) = (1i32 << pass.al, -1i32 << pass.al);
        let mut k = pass.ss;
        if self.eob_run == 0 {
            while k <= pass.se {
                let rs = self.bits.symbol(table)?;
                let (mut run, size) = (i32::from(rs >> 4), rs & 15);
                let mut value = 0;
                if size != 0 {
                    if size != 1 {
                        return Err(corrupt("bad refinement size"));
                    }
                    value = if self.bits.bit()? != 0 { p1 } else { m1 };
                } else if run != 15 {
                    self.eob_run = self.eob_run_length(run as u32)?;
                    break;
                }
                while k <= pass.se {
                    let at = NATURAL_ORDER[k];
                    if block[at] != 0 {
                        self.refine_bit(&mut block[at], p1, m1)?;
                    } else {
                        run -= 1;
                        if run < 0 {
                            break;
                        }
                    }
                    k += 1;
                }
                if value != 0 {
                    block[*NATURAL_ORDER.get(k).ok_or_else(|| corrupt("AC index past the block"))?] = value;
                }
                k += 1;
            }
        }
        if self.eob_run > 0 {
            while k <= pass.se {
                let at = NATURAL_ORDER[k];
                if block[at] != 0 {
                    self.refine_bit(&mut block[at], p1, m1)?;
                }
                k += 1;
            }
            self.eob_run -= 1;
        }
        Ok(())
    }

    fn refine_bit(&mut self, coef: &mut i32, p1: i32, m1: i32) -> Result<()> {
        if self.bits.bit()? != 0 && *coef & p1 == 0 {
            *coef += if *coef >= 0 { p1 } else { m1 };
        }
        Ok(())
    }
}

/// The tables and settings in force when a scan starts.
pub(super) struct Setup<'t> {
    pub dc: &'t [Option<Table>; 4],
    pub ac: &'t [Option<Table>; 4],
    pub restart_interval: usize,
    pub arithmetic: Option<Conditioning>,
    pub progressive: bool,
    pub partial: bool,
}

/// One component of a scan: its place in the frame and its tables.
struct Member {
    component: usize,
    dc: usize,
    ac: usize,
}

enum Entropy<'a> {
    Huffman(Huffman<'a>),
    Arithmetic {
        decoder: Box<arith::Decoder<'a>>,
        conditioning: Conditioning,
        differential: bool,
    },
}

struct Reader<'a> {
    data: &'a [u8],
    entropy: Entropy<'a>,
    pred: Vec<i32>,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], start: usize, members: usize, setup: &Setup<'_>, differential: bool) -> Self {
        let entropy = match setup.arithmetic {
            Some(conditioning) => Entropy::Arithmetic {
                decoder: Box::new(arith::Decoder::new(data, start, conditioning, differential)),
                conditioning,
                differential,
            },
            None => Entropy::Huffman(Huffman::new(data, start)),
        };
        Self {
            data,
            entropy,
            pred: vec![0; members],
        }
    }

    fn position(&self) -> usize {
        match &self.entropy {
            Entropy::Huffman(h) => h.bits.pos,
            Entropy::Arithmetic { decoder, .. } => decoder.position(),
        }
    }

    fn restart(&mut self) -> Result<()> {
        match &mut self.entropy {
            Entropy::Huffman(h) => {
                h.bits.restart()?;
                h.eob_run = 0;
            }
            Entropy::Arithmetic { decoder, .. } => decoder.restart()?,
        }
        self.pred.fill(0);
        Ok(())
    }

    /// Whether the data ended before the unit just read did.
    fn ran_out(&self) -> bool {
        match &self.entropy {
            Entropy::Huffman(h) => h.bits.starved,
            Entropy::Arithmetic { decoder, .. } => decoder.position() >= self.data.len(),
        }
    }

    /// Moves behind the next `RSTn` marker and gives the unit it starts: that of interval `next`, or of a later one when the
    /// number of the marker shows that whole intervals were lost. `usize::MAX` when another marker or the end comes first.
    fn skip_to_restart(&mut self, next: usize, interval: usize) -> usize {
        let Some(number) = self.find_restart() else {
            return usize::MAX;
        };
        let skipped = (number + 8 - (next - 1) % 8) % 8;
        (next + skipped) * interval
    }

    fn find_restart(&mut self) -> Option<usize> {
        let mut at = self.position();
        let number = loop {
            at += self.data.get(at..)?.iter().position(|&b| b == 0xFF)?;
            match *self.data.get(at + 1)? {
                0x00 => at += 2,
                0xFF => at += 1,
                m @ 0xD0..=0xD7 => break usize::from(m - 0xD0),
                _ => return None,
            }
        };
        let start = at + 2;
        match &mut self.entropy {
            Entropy::Huffman(h) => *h = Huffman::new(self.data, start),
            Entropy::Arithmetic {
                decoder,
                conditioning,
                differential,
            } => **decoder = arith::Decoder::new(self.data, start, *conditioning, *differential),
        }
        self.pred.fill(0);
        Some(number)
    }

    fn block(&mut self, pass: Pass, block: &mut [i32], slot: usize, member: &Member, setup: &Setup<'_>) -> Result<()> {
        let (td, ta) = (member.dc, member.ac);
        match &mut self.entropy {
            Entropy::Huffman(h) => h.block(
                pass,
                block,
                &mut self.pred[slot],
                (setup.dc[td].as_ref(), setup.ac[ta].as_ref()),
            ),
            Entropy::Arithmetic { decoder: a, .. } => {
                if !pass.progressive {
                    return a.block(block, slot, td, ta);
                }
                match (pass.dc(), pass.ah == 0) {
                    (true, true) => a.dc_first(block, slot, td, pass.al),
                    (true, false) => {
                        a.dc_refine(block, pass.al);
                        Ok(())
                    }
                    (false, true) => a.ac_first(block, ta, pass.ss, pass.se, pass.al),
                    (false, false) => a.ac_refine(block, ta, pass.ss, pass.se, pass.al),
                }
            }
        }
    }
}

fn parse_header(f: &Frame, header: &[u8], progressive: bool) -> Result<(Vec<Member>, Pass)> {
    let n = usize::from(
        *header
            .first()
            .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
    );
    if n == 0 || n > f.comps.len() || header.len() < 4 + 2 * n {
        return Err(corrupt("bad SOS"));
    }
    let members = (0..n)
        .map(|i| {
            let (id, tables) = (header[1 + 2 * i], header[2 + 2 * i]);
            let component = f
                .comps
                .iter()
                .position(|c| c.id == id)
                .ok_or_else(|| corrupt("unknown scan component"))?;
            Ok(Member {
                component,
                dc: usize::from(tables >> 4) & 3,
                ac: usize::from(tables & 15) & 3,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // Sequential frames code the whole band whatever Ss, Se, Ah and Al say (libjpeg only warns; seen in DICOM files).
    let (ss, se, a) = if progressive {
        (header[1 + 2 * n], header[2 + 2 * n], header[3 + 2 * n])
    } else {
        (0, 63, 0)
    };
    let pass = Pass {
        ss: usize::from(ss),
        se: usize::from(se),
        ah: u32::from(a >> 4),
        al: u32::from(a & 15),
        progressive,
    };
    if progressive {
        let valid = pass.se <= 63
            && pass.ss <= pass.se
            && (pass.ss > 0 || pass.se == 0)
            && (pass.ss == 0 || n == 1)
            && pass.al <= 13
            && (pass.ah == 0 || pass.ah == pass.al + 1);
        if !valid {
            return Err(corrupt("bad progressive scan parameters"));
        }
    }
    Ok((members, pass))
}

/// Reads one scan into the coefficients of `f` and gives the position of the marker after it.
pub(super) fn decode_scan(
    f: &mut Frame,
    header: &[u8],
    data: &[u8],
    start: usize,
    setup: &Setup<'_>,
) -> Result<ScanEnd> {
    let (members, pass) = parse_header(f, header, setup.progressive)?;
    let mut reader = Reader::new(data, start, members.len(), setup, f.differential);
    let single = members.len() == 1;
    let (units_x, units_y, unit_rows) = if single {
        let c = &f.comps[members[0].component];
        (
            (f.width * c.h).div_ceil(8 * f.hmax),
            (f.height * c.v).div_ceil(8 * f.vmax),
            8 * f.vmax / c.v,
        )
    } else {
        (f.width.div_ceil(8 * f.hmax), f.height.div_ceil(8 * f.vmax), 8 * f.vmax)
    };
    let interval = setup.restart_interval;
    let mut first_failed_row = None;
    // The unit where reading continues after damage.
    let mut resume = None;
    for uy in 0..units_y {
        for ux in 0..units_x {
            let index = uy * units_x + ux;
            if resume.is_some_and(|at| index < at) {
                continue;
            }
            let fresh = resume.take().is_some();
            if !fresh && interval > 0 && index > 0 && index.is_multiple_of(interval) {
                if setup.partial {
                    let at = reader.skip_to_restart(index / interval, interval);
                    if at != index {
                        first_failed_row.get_or_insert(uy);
                        resume = Some(at);
                        continue;
                    }
                } else {
                    reader.restart()?;
                }
            }
            let mut step = decode_unit(f, &mut reader, &members, pass, setup, (ux, uy));
            if step.is_ok() && setup.partial && reader.ran_out() {
                step = Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
            }
            let Err(error) = step else {
                continue;
            };
            if !setup.partial || index == 0 {
                return Err(error);
            }
            first_failed_row.get_or_insert(uy);
            if !pass.progressive {
                clear_unit(f, &members, (ux, uy));
            }
            resume = Some(match index.checked_div(interval) {
                Some(current) => reader.skip_to_restart(current + 1, interval),
                None => usize::MAX,
            });
        }
    }
    let rows = first_failed_row.map_or(f.height, |uy| (uy * unit_rows).min(f.height));
    // the scans after the first one only refine what it gave
    if pass.ss == 0 && pass.ah == 0 {
        for m in &members {
            f.comps[m.component].valid_rows = rows;
        }
    }
    let mut p = reader.position();
    while p + 1 < data.len() && !(data[p] == 0xFF && data[p + 1] != 0 && !(0xD0..=0xD7).contains(&data[p + 1])) {
        p += 1;
    }
    Ok(ScanEnd {
        position: p,
        damaged: first_failed_row.is_some(),
    })
}

pub(super) struct ScanEnd {
    pub position: usize,
    pub damaged: bool,
}

/// The blocks of `member` in a unit, as offsets into its coefficients.
fn unit_blocks(
    f: &Frame,
    member: &Member,
    single: bool,
    (ux, uy): (usize, usize),
) -> impl Iterator<Item = usize> + use<> {
    let c = &f.comps[member.component];
    let (h, v) = if single { (1, 1) } else { (c.h, c.v) };
    let stride = c.blocks_w;
    (0..h * v).map(move |i| ((uy * v + i / h) * stride + ux * h + i % h) * 64)
}

fn decode_unit(
    f: &mut Frame,
    reader: &mut Reader<'_>,
    members: &[Member],
    pass: Pass,
    setup: &Setup<'_>,
    unit: (usize, usize),
) -> Result<()> {
    for (slot, member) in members.iter().enumerate() {
        for at in unit_blocks(f, member, members.len() == 1, unit) {
            if f.differential {
                reader.pred[slot] = 0;
            }
            let block = &mut f.comps[member.component].coefs[at..][..64];
            reader.block(pass, block, slot, member, setup)?;
        }
    }
    Ok(())
}

fn clear_unit(f: &mut Frame, members: &[Member], unit: (usize, usize)) {
    for member in members {
        for at in unit_blocks(f, member, members.len() == 1, unit) {
            f.comps[member.component].coefs[at..][..64].fill(0);
        }
    }
}
