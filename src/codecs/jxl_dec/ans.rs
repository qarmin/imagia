//! rANS symbol distributions with the alias table lookup of JPEG XL (12 bit probabilities).

use super::bitreader::BitReader;
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const TOTAL: u32 = 1 << 12;

fn invalid() -> Error {
    Error::corrupt(CODEC, "invalid ANS histogram")
}

#[derive(Clone, Copy, Debug)]
struct Bucket {
    cutoff: u16,
    alias_symbol: u16,
    alias_offset: u16,
    dist: u16,
}

#[derive(Debug)]
pub(crate) struct AnsHistogram {
    buckets: Vec<Bucket>,
    alias_dist: Vec<u16>,
    log_bucket_size: u32,
}

fn read_u8(r: &mut BitReader) -> Result<usize> {
    if r.read_bool()? {
        let n = r.read(3)?;
        Ok(((1u32 << n) + r.read(n)?) as usize)
    } else {
        Ok(0)
    }
}

/// Code of the "log count" of a symbol: a fixed prefix code read least significant bit first.
fn read_log_count(r: &mut BitReader) -> Result<u16> {
    Ok(match r.read(3)? {
        0 => 10,
        1 => {
            let mut value = 12;
            for candidate in [4, 0, 11, 13] {
                if r.read_bool()? {
                    value = candidate;
                    break;
                }
            }
            value
        }
        2 => 7,
        3 => {
            if r.read_bool()? {
                1
            } else {
                3
            }
        }
        4 => 6,
        5 => 8,
        6 => 9,
        _ => {
            if r.read_bool()? {
                2
            } else {
                5
            }
        }
    })
}

/// The distribution of one cluster as 12 bit counts; `table_size` is `1 << log_alphabet_size`.
fn read_counts(r: &mut BitReader, table_size: usize) -> Result<Vec<u16>> {
    let mut dist = vec![0u16; table_size];
    if r.read_bool()? {
        if r.read_bool()? {
            let v0 = read_u8(r)?;
            let v1 = read_u8(r)?;
            if v0 == v1 || v0.max(v1) >= table_size {
                return Err(invalid());
            }
            let prob = r.read(12)? as u16;
            dist[v0] = prob;
            dist[v1] = (TOTAL as u16) - prob;
        } else {
            let v = read_u8(r)?;
            if v >= table_size {
                return Err(invalid());
            }
            dist[v] = TOTAL as u16;
        }
        return Ok(dist);
    }
    if r.read_bool()? {
        let alphabet_size = read_u8(r)? + 1;
        if alphabet_size > table_size {
            return Err(invalid());
        }
        let base = TOTAL as usize / alphabet_size;
        let leftover = TOTAL as usize % alphabet_size;
        dist[..leftover].fill(base as u16 + 1);
        dist[leftover..alphabet_size].fill(base as u16);
        return Ok(dist);
    }

    let mut len = 0u32;
    while len < 3 && r.read_bool()? {
        len += 1;
    }
    let shift = (r.read(len)? + (1 << len) - 1) as i32;
    if shift > 13 {
        return Err(invalid());
    }
    let alphabet_size = read_u8(r)? + 3;
    if alphabet_size > table_size {
        return Err(invalid());
    }
    let mut repeats: Vec<(usize, usize)> = Vec::new();
    let mut omit: Option<(u16, usize)> = None;
    let mut idx = 0;
    while idx < alphabet_size {
        dist[idx] = read_log_count(r)?;
        if dist[idx] == 13 {
            let count = read_u8(r)? + 4;
            if idx + count > alphabet_size {
                return Err(invalid());
            }
            repeats.push((idx, idx + count));
            idx += count;
            continue;
        }
        match &mut omit {
            Some((log, pos)) => {
                if dist[idx] > *log {
                    *log = dist[idx];
                    *pos = idx;
                }
            }
            None => omit = Some((dist[idx], idx)),
        }
        idx += 1;
    }
    let (_, omit_pos) = omit.ok_or_else(invalid)?;
    if dist.get(omit_pos + 1) == Some(&13) {
        return Err(invalid());
    }

    let mut next_repeat = 0usize;
    let mut acc = 0u32;
    let mut prev = 0u16;
    for idx in 0..table_size {
        if next_repeat < repeats.len() && repeats[next_repeat].0 <= idx {
            if repeats[next_repeat].1 == idx {
                next_repeat += 1;
            } else {
                dist[idx] = prev;
                acc += u32::from(prev);
                if acc > TOTAL {
                    return Err(invalid());
                }
                continue;
            }
        }
        let code = dist[idx];
        if code == 0 || idx == omit_pos {
            prev = 0;
            continue;
        }
        let value = if code > 1 {
            let zeros = i32::from(code) - 1;
            let bitcount = (shift - ((12 - zeros) >> 1)).clamp(0, zeros);
            (1u16 << zeros) + ((r.read(bitcount as u32)? as u16) << (zeros - bitcount))
        } else {
            code
        };
        dist[idx] = value;
        prev = value;
        acc += u32::from(value);
        if acc > TOTAL {
            return Err(invalid());
        }
    }
    dist[omit_pos] = (TOTAL - acc) as u16;
    Ok(dist)
}

impl AnsHistogram {
    pub(crate) fn parse(r: &mut BitReader, log_alphabet_size: u32) -> Result<Self> {
        debug_assert!((5..=8).contains(&log_alphabet_size));
        let dist = read_counts(r, 1usize << log_alphabet_size)?;
        Self::from_counts(dist, log_alphabet_size)
    }

    /// The table of a distribution of `1 << log_alphabet_size` 12 bit counts.
    pub(crate) fn from_counts(dist: Vec<u16>, log_alphabet_size: u32) -> Result<Self> {
        let table_size = 1usize << log_alphabet_size;
        let log_bucket_size = 12 - log_alphabet_size;
        let bucket_size = 1u16 << log_bucket_size;
        if dist.len() != table_size || dist.iter().map(|&d| u32::from(d)).sum::<u32>() != TOTAL {
            return Err(invalid());
        }

        if let Some(single) = dist.iter().position(|&d| u32::from(d) == TOTAL) {
            let buckets = (0..table_size)
                .map(|i| Bucket {
                    cutoff: 0,
                    alias_symbol: single as u16,
                    alias_offset: bucket_size * i as u16,
                    dist: TOTAL as u16,
                })
                .collect();
            let mut alias_dist = vec![0; table_size];
            alias_dist[single] = TOTAL as u16;
            return Ok(Self {
                buckets,
                alias_dist,
                log_bucket_size,
            });
        }

        let mut buckets: Vec<Bucket> = dist
            .iter()
            .enumerate()
            .map(|(i, &d)| Bucket {
                cutoff: d,
                alias_symbol: i as u16,
                alias_offset: 0,
                dist: d,
            })
            .collect();
        let mut underfull = Vec::new();
        let mut overfull = Vec::new();
        for (i, b) in buckets.iter().enumerate() {
            match b.cutoff.cmp(&bucket_size) {
                core::cmp::Ordering::Less => underfull.push(i),
                core::cmp::Ordering::Greater => overfull.push(i),
                core::cmp::Ordering::Equal => {}
            }
        }
        while let (Some(o), Some(u)) = (overfull.pop(), underfull.pop()) {
            let by = bucket_size - buckets[u].cutoff;
            buckets[o].cutoff -= by;
            buckets[u].alias_symbol = o as u16;
            buckets[u].alias_offset = buckets[o].cutoff;
            match buckets[o].cutoff.cmp(&bucket_size) {
                core::cmp::Ordering::Less => underfull.push(o),
                core::cmp::Ordering::Greater => overfull.push(o),
                core::cmp::Ordering::Equal => {}
            }
        }
        if !overfull.is_empty() || !underfull.is_empty() {
            return Err(invalid());
        }
        Ok(Self {
            buckets,
            alias_dist: dist,
            log_bucket_size,
        })
    }

    /// The symbol, its offset among the occurrences of that symbol and its count for the low 12 bits `idx` of a state.
    pub(crate) fn locate(&self, idx: u32) -> (u32, u32, u32) {
        let i = (idx >> self.log_bucket_size) as usize;
        let pos = idx & ((1 << self.log_bucket_size) - 1);
        let bucket = self.buckets[i];
        if pos >= u32::from(bucket.cutoff) {
            let s = bucket.alias_symbol as usize;
            let dist = if u32::from(bucket.dist) == TOTAL {
                TOTAL
            } else {
                u32::from(self.alias_dist[s])
            };
            (
                s as u32,
                u32::from(bucket.alias_offset) + pos - u32::from(bucket.cutoff),
                dist,
            )
        } else {
            (i as u32, pos, u32::from(bucket.dist))
        }
    }

    /// Decodes one symbol and renormalises the state, pulling 16 bits when it dropped below 2^16.
    #[inline]
    pub(crate) fn read_symbol(&self, r: &mut BitReader, state: &mut u32) -> u32 {
        let idx = *state & (TOTAL - 1);
        let i = (idx >> self.log_bucket_size) as usize;
        let pos = idx & ((1 << self.log_bucket_size) - 1);
        let bucket = self.buckets[i];
        let (symbol, offset, dist) = if pos >= u32::from(bucket.cutoff) {
            let s = bucket.alias_symbol as usize;
            let dist = if bucket.dist as u32 == TOTAL {
                TOTAL
            } else {
                u32::from(self.alias_dist[s])
            };
            (
                s as u32,
                u32::from(bucket.alias_offset) + pos - u32::from(bucket.cutoff),
                dist,
            )
        } else {
            (i as u32, pos, u32::from(bucket.dist))
        };
        let mut next = (*state >> 12).wrapping_mul(dist).wrapping_add(offset);
        if next < (1 << 16) {
            next = (next << 16) | r.peek(16);
            r.consume(16);
        }
        *state = next;
        symbol
    }

    pub(crate) fn single_symbol(&self) -> Option<u32> {
        let b = self.buckets.first()?;
        (u32::from(b.dist) == TOTAL && b.cutoff == 0).then_some(u32::from(b.alias_symbol))
    }
}
