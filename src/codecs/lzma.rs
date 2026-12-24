//! xz container with LZMA2 data (the public domain `.xz` file format and LZMA specifications of the XZ Utils and LZMA
//! SDK projects). Used by TIFF compression 34925 (libtiff puts a delta filter in front).
//! Filter chains of LZMA2 with an optional delta filter are accepted (no branch converters); header CRC32s are
//! checked, the integrity check of each block is skipped.

use crate::prelude::*;

const MAGIC: [u8; 6] = [0xFD, b'7', b'z', b'X', b'Z', 0];
const FOOTER_MAGIC: [u8; 2] = *b"YZ";
const FILTER_LZMA2: u64 = 0x21;
const FILTER_DELTA: u64 = 0x03;
const PROB_INIT: u16 = 1024;
const STATES: usize = 12;
const POS_STATES_MAX: usize = 16;
const END_POS_MODEL: u32 = 14;
const FULL_DISTANCES: usize = 128;
const ALIGN_BITS: u32 = 4;
const LEN_TO_POS_STATES: usize = 4;

use crate::codecs::fail::Fail;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Fail> {
        let s = self
            .data
            .get(self.at..self.at.checked_add(n).ok_or("xz size")?)
            .ok_or(Fail::truncated("truncated xz data"))?;
        self.at += n;
        Ok(s)
    }

    fn byte(&mut self) -> Result<u8, Fail> {
        Ok(self.take(1)?[0])
    }

    fn vli(&mut self) -> Result<u64, Fail> {
        let mut v = 0_u64;
        for i in 0..9 {
            let b = self.byte()?;
            v |= u64::from(b & 0x7F) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("xz integer too long".into())
    }

    fn align4(&mut self, from: usize) -> Result<(), Fail> {
        let pad = (4 - (self.at - from) % 4) % 4;
        if self.take(pad)?.iter().any(|&b| b != 0) {
            return Err("xz padding not zero".into());
        }
        Ok(())
    }
}

/// Decompresses concatenated xz streams; stops once `limit` bytes are out (the result may be shorter when the data
/// holds less).
pub(crate) fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Fail> {
    let mut r = Reader { data, at: 0 };
    let mut out = Vec::new();
    loop {
        stream(&mut r, &mut out, limit)?;
        if out.len() >= limit {
            out.truncate(limit);
            return Ok(out);
        }
        while r.data.get(r.at..r.at + 4) == Some(&[0; 4]) {
            r.at += 4;
        }
        if r.at >= r.data.len() {
            return Ok(out);
        }
    }
}

/// What a damaged or cut stream gives before it fails, at most `limit` bytes.
pub(crate) fn decompress_partial(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = stream(&mut Reader { data, at: 0 }, &mut out, limit);
    out.truncate(limit);
    out
}

fn check_size(kind: u8) -> usize {
    match kind {
        0 => 0,
        k => 4 << ((k - 1) / 3),
    }
}

fn stream(r: &mut Reader<'_>, out: &mut Vec<u8>, limit: usize) -> Result<(), Fail> {
    if r.take(6)? != MAGIC {
        return Err("not an xz stream".into());
    }
    let flags = r.take(2)?;
    let crc = r.take(4)?;
    if flags[0] != 0 || flags[1] > 0x0F || crc32(flags).to_le_bytes() != crc {
        return Err("bad xz stream header".into());
    }
    let check = check_size(flags[1]);
    loop {
        let header_start = r.at;
        let size_byte = r.byte()?;
        if size_byte == 0 {
            return index_and_footer(r, header_start, flags);
        }
        let header_len = (usize::from(size_byte) + 1) * 4;
        r.at = header_start;
        let header = r.take(header_len)?;
        let (body, crc) = header.split_at(header_len - 4);
        if crc32(body).to_le_bytes() != crc {
            return Err(Fail::checksum("bad xz block header CRC"));
        }
        let delta = block_header(&body[1..])?;
        let data_start = r.at;
        let block_start = out.len();
        let read = lzma2(r, out, limit);
        if let Some(distance) = delta {
            let block = &mut out[block_start..];
            for i in distance..block.len() {
                block[i] = block[i].wrapping_add(block[i - distance]);
            }
        }
        read?;
        if out.len() >= limit {
            return Ok(());
        }
        r.align4(data_start)?;
        r.take(check)?;
    }
}

/// The filter chain of a block header: an optional delta filter (its distance) in front of LZMA2.
fn block_header(body: &[u8]) -> Result<Option<usize>, Fail> {
    let mut h = Reader { data: body, at: 0 };
    let flags = h.byte()?;
    if flags & 0x3C != 0 {
        return Err("reserved xz block flags".into());
    }
    if flags & 0x40 != 0 {
        h.vli()?;
    }
    if flags & 0x80 != 0 {
        h.vli()?;
    }
    let delta = match flags & 3 {
        0 => None,
        1 => {
            if h.vli()? != FILTER_DELTA || h.vli()? != 1 {
                return Err("xz filters other than delta and LZMA2 are not supported".into());
            }
            Some(usize::from(h.byte()?) + 1)
        }
        _ => return Err("xz filters other than delta and LZMA2 are not supported".into()),
    };
    if h.vli()? != FILTER_LZMA2 || h.vli()? != 1 {
        return Err("xz filters other than delta and LZMA2 are not supported".into());
    }
    if h.byte()? > 40 {
        return Err("bad LZMA2 dictionary size".into());
    }
    Ok(delta)
}

fn index_and_footer(r: &mut Reader<'_>, start: usize, flags: &[u8]) -> Result<(), Fail> {
    let records = r.vli()?;
    for _ in 0..records {
        r.vli()?;
        r.vli()?;
    }
    r.align4(start)?;
    let crc = r.take(4)?;
    if crc32(&r.data[start..r.at - 4]).to_le_bytes() != crc {
        return Err(Fail::checksum("bad xz index CRC"));
    }
    let footer = r.take(12)?;
    if footer[10..] != FOOTER_MAGIC || footer[8..10] != *flags {
        return Err("bad xz stream footer".into());
    }
    Ok(())
}

struct Range<'a> {
    data: &'a [u8],
    at: usize,
    range: u32,
    code: u32,
}

impl<'a> Range<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Fail> {
        if data.len() < 5 || data[0] != 0 {
            return Err("bad LZMA range coder start".into());
        }
        let code = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
        Ok(Self {
            data,
            at: 5,
            range: u32::MAX,
            code,
        })
    }

    /// Bytes behind the end of the chunk were needed, zeros took their place.
    #[inline]
    fn overrun(&self) -> bool {
        self.at > self.data.len()
    }

    #[inline]
    fn normalize(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = (self.code << 8) | u32::from(self.data.get(self.at).copied().unwrap_or(0));
            self.at += 1;
        }
    }

    #[inline]
    fn bit(&mut self, prob: &mut u16) -> u32 {
        let bound = (self.range >> 11) * u32::from(*prob);
        let bit = if self.code < bound {
            self.range = bound;
            *prob += (2048 - *prob) >> 5;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *prob -= *prob >> 5;
            1
        };
        self.normalize();
        bit
    }

    fn direct(&mut self, count: u32) -> u32 {
        let mut v = 0;
        for _ in 0..count {
            self.range >>= 1;
            let bit = u32::from(self.code >= self.range);
            if bit == 1 {
                self.code -= self.range;
            }
            v = (v << 1) | bit;
            self.normalize();
        }
        v
    }

    fn tree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1;
        for _ in 0..bits {
            m = (m << 1) | self.bit(&mut probs[m as usize]);
        }
        m - (1 << bits)
    }

    fn reverse_tree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1;
        let mut v = 0;
        for i in 0..bits {
            let bit = self.bit(&mut probs[m as usize]);
            m = (m << 1) | bit;
            v |= bit << i;
        }
        v
    }
}

#[derive(Clone)]
struct LenCoder {
    choice: [u16; 2],
    low: [[u16; 8]; POS_STATES_MAX],
    mid: [[u16; 8]; POS_STATES_MAX],
    high: [u16; 256],
}

impl LenCoder {
    fn new() -> Self {
        Self {
            choice: [PROB_INIT; 2],
            low: [[PROB_INIT; 8]; POS_STATES_MAX],
            mid: [[PROB_INIT; 8]; POS_STATES_MAX],
            high: [PROB_INIT; 256],
        }
    }

    fn decode(&mut self, rc: &mut Range<'_>, pos_state: usize) -> u32 {
        if rc.bit(&mut self.choice[0]) == 0 {
            rc.tree(&mut self.low[pos_state], 3)
        } else if rc.bit(&mut self.choice[1]) == 0 {
            8 + rc.tree(&mut self.mid[pos_state], 3)
        } else {
            16 + rc.tree(&mut self.high, 8)
        }
    }
}

#[derive(Clone, Copy)]
struct Props {
    lc: u32,
    lp: u32,
    pb: u32,
}

impl Props {
    fn parse(b: u8) -> Result<Self, Fail> {
        let b = u32::from(b);
        if b >= 9 * 5 * 5 {
            return Err("bad LZMA properties".into());
        }
        let p = Self {
            lc: b % 9,
            lp: b / 9 % 5,
            pb: b / 45,
        };
        if p.lc + p.lp > 4 {
            return Err("bad LZMA2 properties".into());
        }
        Ok(p)
    }
}

struct Lzma {
    props: Props,
    literal: Vec<u16>,
    is_match: [u16; STATES * POS_STATES_MAX],
    is_rep: [u16; STATES],
    is_rep_g0: [u16; STATES],
    is_rep_g1: [u16; STATES],
    is_rep_g2: [u16; STATES],
    is_rep0_long: [u16; STATES * POS_STATES_MAX],
    pos_slot: [[u16; 64]; LEN_TO_POS_STATES],
    pos: [u16; 1 + FULL_DISTANCES - END_POS_MODEL as usize],
    align: [u16; 1 << ALIGN_BITS],
    len: LenCoder,
    rep_len: LenCoder,
    state: usize,
    reps: [u32; 4],
}

impl Lzma {
    fn new(props: Props) -> Self {
        Self {
            props,
            literal: vec![PROB_INIT; 0x300 << (props.lc + props.lp)],
            is_match: [PROB_INIT; STATES * POS_STATES_MAX],
            is_rep: [PROB_INIT; STATES],
            is_rep_g0: [PROB_INIT; STATES],
            is_rep_g1: [PROB_INIT; STATES],
            is_rep_g2: [PROB_INIT; STATES],
            is_rep0_long: [PROB_INIT; STATES * POS_STATES_MAX],
            pos_slot: [[PROB_INIT; 64]; LEN_TO_POS_STATES],
            pos: [PROB_INIT; 1 + FULL_DISTANCES - END_POS_MODEL as usize],
            align: [PROB_INIT; 1 << ALIGN_BITS],
            len: LenCoder::new(),
            rep_len: LenCoder::new(),
            state: 0,
            reps: [0; 4],
        }
    }

    fn distance(&mut self, rc: &mut Range<'_>, len: u32) -> u32 {
        let len_state = (len as usize).min(LEN_TO_POS_STATES - 1);
        let slot = rc.tree(&mut self.pos_slot[len_state], 6);
        if slot < 4 {
            return slot;
        }
        let direct = (slot >> 1) - 1;
        let base = (2 | (slot & 1)) << direct;
        if slot < END_POS_MODEL {
            let at = (base - slot) as usize;
            base + rc.reverse_tree(&mut self.pos[at..], direct)
        } else {
            base + (rc.direct(direct - ALIGN_BITS) << ALIGN_BITS) + rc.reverse_tree(&mut self.align, ALIGN_BITS)
        }
    }

    /// Decodes until `out` holds `end` bytes; `dict_start` is where the dictionary was last reset. When the chunk ends too early
    /// `out` keeps the symbols that needed none of the missing bytes.
    fn run(&mut self, rc: &mut Range<'_>, out: &mut Vec<u8>, dict_start: usize, end: usize) -> Result<(), Fail> {
        let pb_mask = (1 << self.props.pb) - 1;
        let lp_mask = (1 << self.props.lp) - 1;
        let mut certain = out.len();
        while out.len() < end && !rc.overrun() {
            certain = out.len();
            let pos = out.len() - dict_start;
            let pos_state = pos & pb_mask;
            let s = self.state;
            if rc.bit(&mut self.is_match[(s << 4) + pos_state]) == 0 {
                let prev = if pos > 0 { out[out.len() - 1] } else { 0 };
                let lit_state = ((pos & lp_mask) << self.props.lc) + (usize::from(prev) >> (8 - self.props.lc));
                let probs = &mut self.literal[0x300 * lit_state..0x300 * (lit_state + 1)];
                let mut symbol = 1_usize;
                if s >= 7 {
                    let back = self.reps[0] as usize + 1;
                    let mut match_byte = usize::from(out[out.len() - back]);
                    while symbol < 0x100 {
                        let match_bit = (match_byte >> 7) & 1;
                        match_byte <<= 1;
                        let bit = rc.bit(&mut probs[((1 + match_bit) << 8) + symbol]) as usize;
                        symbol = (symbol << 1) | bit;
                        if match_bit != bit {
                            break;
                        }
                    }
                }
                while symbol < 0x100 {
                    symbol = (symbol << 1) | rc.bit(&mut probs[symbol]) as usize;
                }
                out.push((symbol - 0x100) as u8);
                self.state = match s {
                    0..4 => 0,
                    4..10 => s - 3,
                    _ => s - 6,
                };
                continue;
            }
            let len = if rc.bit(&mut self.is_rep[s]) != 0 {
                if pos == 0 {
                    return Err("LZMA repeat before any data".into());
                }
                if rc.bit(&mut self.is_rep_g0[s]) == 0 {
                    if rc.bit(&mut self.is_rep0_long[(s << 4) + pos_state]) == 0 {
                        self.state = if s < 7 { 9 } else { 11 };
                        let b = out[out.len() - self.reps[0] as usize - 1];
                        out.push(b);
                        continue;
                    }
                } else {
                    let dist = if rc.bit(&mut self.is_rep_g1[s]) == 0 {
                        self.reps[1]
                    } else {
                        let d = if rc.bit(&mut self.is_rep_g2[s]) == 0 {
                            self.reps[2]
                        } else {
                            let d = self.reps[3];
                            self.reps[3] = self.reps[2];
                            d
                        };
                        self.reps[2] = self.reps[1];
                        d
                    };
                    self.reps[1] = self.reps[0];
                    self.reps[0] = dist;
                }
                self.state = if s < 7 { 8 } else { 11 };
                self.rep_len.decode(rc, pos_state)
            } else {
                self.reps = [0, self.reps[0], self.reps[1], self.reps[2]];
                let len = self.len.decode(rc, pos_state);
                self.state = if s < 7 { 7 } else { 10 };
                let dist = self.distance(rc, len);
                if dist == u32::MAX {
                    return Err("LZMA end marker inside LZMA2".into());
                }
                if dist as usize >= pos {
                    return Err("LZMA distance beyond the dictionary".into());
                }
                self.reps[0] = dist;
                len
            };
            let back = self.reps[0] as usize + 1;
            let count = (len as usize + 2).min(end - out.len());
            let from = out.len() - back;
            if back >= count {
                out.extend_from_within(from..from + count);
            } else {
                for i in 0..count {
                    out.push(out[from + i]);
                }
            }
        }
        if rc.overrun() {
            out.truncate(certain);
            return Err("LZMA2 chunk overruns its packed size".into());
        }
        Ok(())
    }
}

/// One block of LZMA2 chunks, appended to `out`.
fn lzma2(r: &mut Reader<'_>, out: &mut Vec<u8>, limit: usize) -> Result<(), Fail> {
    let mut dict_start = out.len();
    let mut lzma: Option<Lzma> = None;
    let mut need_dict_reset = true;
    loop {
        let control = r.byte()?;
        if control == 0 {
            return Ok(());
        }
        if control < 0x80 {
            if control > 2 {
                return Err("bad LZMA2 chunk".into());
            }
            let size = usize::from(u16::from_be_bytes([r.byte()?, r.byte()?])) + 1;
            if control == 1 {
                dict_start = out.len();
                need_dict_reset = false;
            } else if need_dict_reset {
                return Err("LZMA2 data without a dictionary reset".into());
            }
            let stored = r.data.get(r.at..).unwrap_or_default();
            out.extend_from_slice(&stored[..size.min(stored.len())]);
            r.take(size)?;
        } else {
            let unpacked =
                ((usize::from(control & 0x1F) << 16) | usize::from(u16::from_be_bytes([r.byte()?, r.byte()?]))) + 1;
            let packed = usize::from(u16::from_be_bytes([r.byte()?, r.byte()?])) + 1;
            let reset = (control >> 5) & 3;
            if reset == 3 {
                dict_start = out.len();
                need_dict_reset = false;
            } else if need_dict_reset {
                return Err("LZMA2 data without a dictionary reset".into());
            }
            if reset >= 2 {
                lzma = Some(Lzma::new(Props::parse(r.byte()?)?));
            } else if reset == 1 {
                let props = lzma.as_ref().ok_or("LZMA2 state reset without properties")?.props;
                lzma = Some(Lzma::new(props));
            }
            let state = lzma.as_mut().ok_or("LZMA2 chunk without properties")?;
            let stored = r.data.get(r.at..).unwrap_or_default();
            let chunk = &stored[..packed.min(stored.len())];
            let end = out.len() + unpacked;
            let read = Range::new(chunk).and_then(|mut rc| state.run(&mut rc, out, dict_start, end));
            // a cut chunk is reported as such, whatever it did to the decoder
            r.take(packed)?;
            read?;
        }
        if out.len() >= limit {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_stream_of_uncompressed_chunks() {
        let flags = [0, 0];
        let mut s = MAGIC.to_vec();
        s.extend_from_slice(&flags);
        s.extend_from_slice(&crc32(&flags).to_le_bytes());
        let header = [2_u8, 0, 0x21, 1, 16, 0, 0, 0];
        let mut h = header.to_vec();
        h.extend_from_slice(&crc32(&header).to_le_bytes());
        s.extend_from_slice(&h);
        s.extend_from_slice(&[1, 0, 4, b'h', b'e', b'l', b'l', b'o', 0]);
        while !s.len().is_multiple_of(4) {
            s.push(0);
        }
        assert_eq!(decompress(&s, 5).unwrap(), b"hello");
    }

    #[test]
    fn refuses_a_bad_header() {
        decompress(b"not xz at all", 10).unwrap_err();
    }
}
