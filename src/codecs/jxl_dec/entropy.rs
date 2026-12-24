//! Entropy decoder of JPEG XL: clustered distributions (ANS or prefix codes), hybrid integers and LZ77.

use alloc::sync::Arc;

use super::{
    ans::AnsHistogram,
    bitreader::{BitReader, U32Dist},
    prefix::PrefixHistogram,
};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const ANS_FINAL_STATE: u32 = 0x13_0000;
const WINDOW_MASK: u32 = (1 << 20) - 1;

fn corrupt(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// Bits needed to store values `0..=x`.
fn bits_for(x: u32) -> u32 {
    if x >= 0x8000_0000 {
        32
    } else {
        (x + 1).next_power_of_two().trailing_zeros()
    }
}

#[derive(Clone, Copy, Debug)]
struct IntConfig {
    split_exponent: u32,
    msb_in_token: u32,
    lsb_in_token: u32,
}

impl IntConfig {
    fn parse(r: &mut BitReader, log_alphabet_size: u32) -> Result<Self> {
        let split_exponent = r.read(bits_for(log_alphabet_size))?;
        if split_exponent > log_alphabet_size {
            return Err(corrupt("split exponent"));
        }
        let (msb_in_token, lsb_in_token) = if split_exponent == log_alphabet_size {
            (0, 0)
        } else {
            let msb = r.read(bits_for(split_exponent))?;
            if msb > split_exponent {
                return Err(corrupt("msb in token"));
            }
            let lsb = r.read(bits_for(split_exponent - msb))?;
            (msb, lsb)
        };
        if msb_in_token + lsb_in_token > split_exponent {
            return Err(corrupt("hybrid integer config"));
        }
        Ok(Self {
            split_exponent,
            msb_in_token,
            lsb_in_token,
        })
    }

    fn read(&self, r: &mut BitReader, token: u32) -> u32 {
        let split = 1u32 << self.split_exponent;
        if token < split {
            return token;
        }
        let low_count = self.msb_in_token + self.lsb_in_token;
        let n = (self.split_exponent - low_count + ((token - split) >> low_count)) & 31;
        let rest = u64::from(r.peek(n));
        r.consume(n);
        let low = u64::from(token & ((1 << self.lsb_in_token) - 1));
        let high =
            u64::from(((token >> self.lsb_in_token) & ((1 << self.msb_in_token) - 1)) | (1 << self.msb_in_token));
        ((((high << n) | rest) << self.lsb_in_token) | low) as u32
    }
}

#[derive(Debug)]
enum Code {
    Prefix(Vec<PrefixHistogram>),
    Ans(Vec<AnsHistogram>),
}

#[derive(Clone, Debug)]
struct Lz77Params {
    min_symbol: u32,
    min_length: u32,
    length_config: IntConfig,
}

#[derive(Clone, Debug, Default)]
struct Lz77State {
    window: Vec<u32>,
    num_to_copy: u32,
    copy_pos: u32,
    num_decoded: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Decoder {
    clusters: Arc<Vec<u8>>,
    configs: Arc<Vec<IntConfig>>,
    code: Arc<Code>,
    lz77: Option<Lz77Params>,
    lz77_state: Lz77State,
    ans_state: u32,
    started: bool,
}

const SPECIAL_DISTANCES: [[i8; 2]; 120] = [
    [0, 1],
    [1, 0],
    [1, 1],
    [-1, 1],
    [0, 2],
    [2, 0],
    [1, 2],
    [-1, 2],
    [2, 1],
    [-2, 1],
    [2, 2],
    [-2, 2],
    [0, 3],
    [3, 0],
    [1, 3],
    [-1, 3],
    [3, 1],
    [-3, 1],
    [2, 3],
    [-2, 3],
    [3, 2],
    [-3, 2],
    [0, 4],
    [4, 0],
    [1, 4],
    [-1, 4],
    [4, 1],
    [-4, 1],
    [3, 3],
    [-3, 3],
    [2, 4],
    [-2, 4],
    [4, 2],
    [-4, 2],
    [0, 5],
    [3, 4],
    [-3, 4],
    [4, 3],
    [-4, 3],
    [5, 0],
    [1, 5],
    [-1, 5],
    [5, 1],
    [-5, 1],
    [2, 5],
    [-2, 5],
    [5, 2],
    [-5, 2],
    [4, 4],
    [-4, 4],
    [3, 5],
    [-3, 5],
    [5, 3],
    [-5, 3],
    [0, 6],
    [6, 0],
    [1, 6],
    [-1, 6],
    [6, 1],
    [-6, 1],
    [2, 6],
    [-2, 6],
    [6, 2],
    [-6, 2],
    [4, 5],
    [-4, 5],
    [5, 4],
    [-5, 4],
    [3, 6],
    [-3, 6],
    [6, 3],
    [-6, 3],
    [0, 7],
    [7, 0],
    [1, 7],
    [-1, 7],
    [5, 5],
    [-5, 5],
    [7, 1],
    [-7, 1],
    [4, 6],
    [-4, 6],
    [6, 4],
    [-6, 4],
    [2, 7],
    [-2, 7],
    [7, 2],
    [-7, 2],
    [3, 7],
    [-3, 7],
    [7, 3],
    [-7, 3],
    [5, 6],
    [-5, 6],
    [6, 5],
    [-6, 5],
    [8, 0],
    [4, 7],
    [-4, 7],
    [7, 4],
    [-7, 4],
    [8, 1],
    [8, 2],
    [6, 6],
    [-6, 6],
    [8, 3],
    [5, 7],
    [-5, 7],
    [7, 5],
    [-7, 5],
    [8, 4],
    [6, 7],
    [-6, 7],
    [7, 6],
    [-7, 6],
    [8, 5],
    [7, 7],
    [-7, 7],
    [8, 6],
    [8, 7],
];

impl Decoder {
    /// Reads the LZ77 flag, the clustering, the integer configs and the distributions of `num_dist` contexts.
    pub(crate) fn parse(r: &mut BitReader, num_dist: usize) -> Result<Self> {
        Self::parse_inner(r, num_dist, true)
    }

    fn parse_inner(r: &mut BitReader, num_dist: usize, allow_lz77: bool) -> Result<Self> {
        let lz77 = if r.read_bool()? {
            if !allow_lz77 {
                return Err(corrupt("LZ77 not allowed here"));
            }
            let min_symbol = r.read_u32([
                U32Dist::Val(224),
                U32Dist::Val(512),
                U32Dist::Val(4096),
                U32Dist::BitsOffset(15, 8),
            ])?;
            let min_length = r.read_u32([
                U32Dist::Val(3),
                U32Dist::Val(4),
                U32Dist::BitsOffset(2, 5),
                U32Dist::BitsOffset(8, 9),
            ])?;
            let length_config = IntConfig::parse(r, 8)?;
            Some(Lz77Params {
                min_symbol,
                min_length,
                length_config,
            })
        } else {
            None
        };
        let num_dist = num_dist + usize::from(lz77.is_some());
        let (num_clusters, clusters) = read_clusters(r, num_dist)?;
        let use_prefix = r.read_bool()?;
        let log_alphabet_size = if use_prefix { 15 } else { 5 + r.read(2)? };
        let mut configs = Vec::with_capacity(num_clusters);
        for _ in 0..num_clusters {
            configs.push(IntConfig::parse(r, log_alphabet_size)?);
        }
        let code = if use_prefix {
            let mut counts = Vec::with_capacity(num_clusters);
            for _ in 0..num_clusters {
                let count = if r.read_bool()? {
                    let n = r.read(4)?;
                    1 + (1u32 << n) + r.read(n)?
                } else {
                    1
                };
                if count > 1 << 15 {
                    return Err(corrupt("prefix alphabet size"));
                }
                counts.push(count);
            }
            let mut histograms = Vec::with_capacity(num_clusters);
            for count in counts {
                histograms.push(PrefixHistogram::parse(r, count)?);
            }
            Code::Prefix(histograms)
        } else {
            let mut histograms = Vec::with_capacity(num_clusters);
            for _ in 0..num_clusters {
                histograms.push(AnsHistogram::parse(r, log_alphabet_size)?);
            }
            Code::Ans(histograms)
        };
        Ok(Self {
            clusters: Arc::new(clusters),
            configs: Arc::new(configs),
            code: Arc::new(code),
            lz77,
            lz77_state: Lz77State::default(),
            ans_state: 0,
            started: false,
        })
    }

    /// Reads the initial ANS state; call it once at the start of every entropy coded stream (prefix codes need nothing).
    pub(crate) fn begin(&mut self, r: &mut BitReader) -> Result<()> {
        if let Code::Ans(_) = *self.code {
            self.ans_state = r.read(32)?;
        }
        self.started = true;
        Ok(())
    }

    /// Checks the ANS final state and that the reader did not run past its data.
    pub(crate) fn finalize(&self, r: &BitReader) -> Result<()> {
        if r.overrun() {
            return Err(corrupt("truncated entropy coded stream").with_kind(crate::ErrorKind::Truncated));
        }
        if let Code::Ans(_) = *self.code
            && self.ans_state != ANS_FINAL_STATE
        {
            return Err(corrupt("ANS final state"));
        }
        Ok(())
    }

    pub(crate) fn cluster_map(&self) -> &[u8] {
        &self.clusters
    }

    pub(crate) fn num_clusters(&self) -> usize {
        self.configs.len()
    }

    /// The token every read of this cluster yields when its distribution has a single symbol and no LZ77 is active.
    pub(crate) fn single_token(&self, cluster: u8) -> Option<u32> {
        if self.lz77.is_some() {
            return None;
        }
        let symbol = match &*self.code {
            Code::Prefix(h) => h.get(cluster as usize)?.single_symbol()?,
            Code::Ans(h) => h.get(cluster as usize)?.single_symbol()?,
        };
        (symbol < (1 << self.configs[cluster as usize].split_exponent)).then_some(symbol)
    }

    fn symbol(&mut self, r: &mut BitReader, cluster: u8) -> Result<u32> {
        if !self.started {
            self.begin(r)?;
        }
        let c = cluster as usize;
        match &*self.code {
            Code::Prefix(h) => Ok(h.get(c).ok_or_else(|| corrupt("cluster index"))?.read_symbol(r)),
            Code::Ans(h) => Ok(h
                .get(c)
                .ok_or_else(|| corrupt("cluster index"))?
                .read_symbol(r, &mut self.ans_state)),
        }
    }

    /// Reads one integer of context `ctx`; `dist_multiplier` (the image width in modular streams, else 0) shapes LZ77 distances.
    pub(crate) fn read(&mut self, r: &mut BitReader, ctx: usize, dist_multiplier: u32) -> Result<u32> {
        let cluster = *self.clusters.get(ctx).ok_or_else(|| corrupt("context index"))?;
        self.read_clustered(r, cluster, dist_multiplier)
    }

    pub(crate) fn read_clustered(&mut self, r: &mut BitReader, cluster: u8, dist_multiplier: u32) -> Result<u32> {
        let Some(lz) = self.lz77.clone() else {
            let token = self.symbol(r, cluster)?;
            return Ok(self.configs[cluster as usize].read(r, token));
        };
        let value;
        if self.lz77_state.num_to_copy > 0 {
            value = self.lz77_state.window[(self.lz77_state.copy_pos & WINDOW_MASK) as usize];
            self.lz77_state.copy_pos = self.lz77_state.copy_pos.wrapping_add(1);
            self.lz77_state.num_to_copy -= 1;
        } else {
            let token = self.symbol(r, cluster)?;
            if token >= lz.min_symbol {
                if self.lz77_state.num_decoded == 0 {
                    return Err(corrupt("LZ77 repeat before any symbol"));
                }
                let dist_cluster = *self.clusters.last().expect("clusters are not empty");
                let count = lz.length_config.read(r, token - lz.min_symbol);
                self.lz77_state.num_to_copy = count.checked_add(lz.min_length).ok_or_else(|| corrupt("LZ77 length"))?;
                let dist_token = self.symbol(r, dist_cluster)?;
                let distance = self.configs[dist_cluster as usize].read(r, dist_token);
                let distance = if dist_multiplier == 0 {
                    distance
                } else if distance < 120 {
                    let [offset, row] = SPECIAL_DISTANCES[distance as usize];
                    let d = i64::from(offset) + i64::from(dist_multiplier) * i64::from(row);
                    (d - 1).clamp(0, i64::from(u32::MAX)) as u32
                } else {
                    distance - 120
                };
                let distance = (distance.min(WINDOW_MASK) + 1).min(self.lz77_state.num_decoded);
                self.lz77_state.copy_pos = self.lz77_state.num_decoded - distance;
                value = self.lz77_state.window[(self.lz77_state.copy_pos & WINDOW_MASK) as usize];
                self.lz77_state.copy_pos = self.lz77_state.copy_pos.wrapping_add(1);
                self.lz77_state.num_to_copy -= 1;
            } else {
                value = self.configs[cluster as usize].read(r, token);
            }
        }
        let at = (self.lz77_state.num_decoded & WINDOW_MASK) as usize;
        if self.lz77_state.window.len() <= at {
            self.lz77_state.window.push(value);
        } else {
            self.lz77_state.window[at] = value;
        }
        self.lz77_state.num_decoded = self.lz77_state.num_decoded.wrapping_add(1);
        Ok(value)
    }
}

/// Context map: which of `num_dist` distributions share a cluster; returns the cluster count and the map.
pub(crate) fn read_clusters(r: &mut BitReader, num_dist: usize) -> Result<(usize, Vec<u8>)> {
    if num_dist == 1 {
        return Ok((1, vec![0]));
    }
    if num_dist == 0 || num_dist > 1 << 20 {
        return Err(corrupt("number of contexts"));
    }
    let map = if r.read_bool()? {
        let bits = r.read(2)?;
        let mut map = Vec::with_capacity(num_dist);
        for _ in 0..num_dist {
            map.push(r.read(bits)? as u8);
        }
        map
    } else {
        let use_mtf = r.read_bool()?;
        let mut inner = Decoder::parse_inner(r, 1, num_dist > 2)?;
        inner.begin(r)?;
        let mut map = Vec::with_capacity(num_dist);
        for _ in 0..num_dist {
            let v = inner.read(r, 0, 0)?;
            map.push(u8::try_from(v).map_err(|_| corrupt("cluster index"))?);
        }
        inner.finalize(r)?;
        if use_mtf {
            let mut mtf: Vec<u8> = (0..=255).collect();
            for entry in &mut map {
                let at = *entry as usize;
                let value = mtf[at];
                *entry = value;
                mtf.remove(at);
                mtf.insert(0, value);
            }
        }
        map
    };
    let clusters = usize::from(*map.iter().max().expect("not empty")) + 1;
    let mut seen = [false; 256];
    for &c in &map {
        seen[c as usize] = true;
    }
    if seen[..clusters].iter().any(|&s| !s) {
        return Err(corrupt("cluster map has a hole"));
    }
    Ok((clusters, map))
}

/// Permutation coded with Lehmer codes (TOC and `VarDCT` group order); the first `skip` entries stay in place.
pub(crate) fn read_permutation(r: &mut BitReader, decoder: &mut Decoder, size: u32, skip: u32) -> Result<Vec<usize>> {
    let context = |x: u32| bits_for(x).min(7) as usize;
    let end = decoder.read(r, context(size), 0)?;
    if end > size.saturating_sub(skip) {
        return Err(corrupt("permutation length"));
    }
    let mut lehmer = Vec::with_capacity(end as usize);
    let mut previous = 0u32;
    for i in 0..end {
        let v = decoder.read(r, context(previous), 0)?;
        if v >= size - skip - i {
            return Err(corrupt("permutation entry"));
        }
        lehmer.push(v);
        previous = v;
    }
    let mut rest: Vec<usize> = (skip as usize..size as usize).collect();
    let mut permutation: Vec<usize> = (0..skip as usize).collect();
    for v in lehmer {
        permutation.push(rest.remove(v as usize));
    }
    permutation.extend(rest);
    Ok(permutation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_integer_below_the_split_is_the_token() {
        let config = IntConfig {
            split_exponent: 4,
            msb_in_token: 1,
            lsb_in_token: 1,
        };
        let mut r = BitReader::new(&[0xFF; 4]);
        assert_eq!(config.read(&mut r, 9), 9);
        assert_eq!(r.bit_position(), 0);
    }

    #[test]
    fn hybrid_integer_above_the_split_reads_extra_bits() {
        // split 16, msb 2, lsb 0: token 20 reads 3 extra bits below the high part 0b100
        let config = IntConfig {
            split_exponent: 4,
            msb_in_token: 2,
            lsb_in_token: 0,
        };
        let mut r = BitReader::new(&[0b101]);
        let token = 16 + 4;
        let n = 4 - 2 + ((token - 16) >> 2);
        assert_eq!(n, 3);
        let high = (token & 3) | 4;
        assert_eq!(config.read(&mut r, token), (high << 3) | 0b101);
    }

    #[test]
    fn int_config_with_full_split_exponent_has_no_extra_fields() {
        // log_alphabet_size 5 needs 3 bits for the split exponent; 5 = 0b101
        let mut r = BitReader::new(&[0b101]);
        let c = IntConfig::parse(&mut r, 5).unwrap();
        assert_eq!((c.split_exponent, c.msb_in_token, c.lsb_in_token), (5, 0, 0));
        assert_eq!(r.bit_position(), 3);
    }

    #[test]
    fn simple_context_map() {
        // not a single distribution: is_simple = 1, bits = 1, entries 0 1 1 0
        let mut bits = 0u32;
        let mut put = |n: u32, v: u32, used: &mut u32| {
            bits |= v << *used;
            *used += n;
        };
        let mut used = 0;
        put(1, 1, &mut used);
        put(2, 1, &mut used);
        for v in [0, 1, 1, 0] {
            put(1, v, &mut used);
        }
        let bytes = bits.to_le_bytes();
        let (clusters, map) = read_clusters(&mut BitReader::new(&bytes), 4).unwrap();
        assert_eq!((clusters, map), (2, vec![0, 1, 1, 0]));
    }

    #[test]
    fn cluster_map_with_a_hole_is_rejected() {
        let mut bits = 0u32;
        let mut used = 0;
        for (n, v) in [(1, 1), (2, 2), (2, 0), (2, 2)] {
            bits |= v << used;
            used += n;
        }
        let bytes = bits.to_le_bytes();
        read_clusters(&mut BitReader::new(&bytes), 2).unwrap_err();
    }

    #[test]
    fn single_context_needs_no_bits() {
        let (n, map) = read_clusters(&mut BitReader::new(&[]), 1).unwrap();
        assert_eq!((n, map), (1, vec![0]));
    }
}
