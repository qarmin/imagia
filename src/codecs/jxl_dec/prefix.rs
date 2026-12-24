//! Brotli style prefix codes (canonical Huffman, least significant bit first) as used by JPEG XL entropy coding.

use super::bitreader::BitReader;
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const MAX_BITS: usize = 15;

fn invalid() -> Error {
    Error::corrupt(CODEC, "invalid prefix code")
}

#[derive(Debug)]
pub(crate) struct PrefixHistogram {
    /// Indexed by the next `max_len` input bits: symbol and code length.
    table: Vec<(u16, u8)>,
    max_len: u32,
}

impl PrefixHistogram {
    fn single(symbol: u16) -> Self {
        Self {
            table: vec![(symbol, 0)],
            max_len: 0,
        }
    }

    fn from_lengths(lengths: &[u8]) -> Result<Self> {
        let max_len = lengths.iter().copied().max().unwrap_or(0) as usize;
        if max_len == 0 || max_len > MAX_BITS {
            return Err(invalid());
        }
        let mut count = [0u32; MAX_BITS + 1];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let kraft: u32 = (1..=MAX_BITS).map(|l| count[l] << (MAX_BITS - l)).sum();
        if kraft != 1 << MAX_BITS {
            return Err(invalid());
        }
        let mut next_code = [0u32; MAX_BITS + 1];
        let mut code = 0u32;
        for l in 1..=MAX_BITS {
            code = (code + count[l - 1]) << 1;
            next_code[l] = code;
        }
        let mut table = vec![(0u16, 0u8); 1 << max_len];
        for (symbol, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let l = l as usize;
            let code = next_code[l];
            next_code[l] += 1;
            let reversed = (code.reverse_bits() >> (32 - l)) as usize;
            let mut at = reversed;
            while at < table.len() {
                table[at] = (symbol as u16, l as u8);
                at += 1 << l;
            }
        }
        Ok(Self {
            table,
            max_len: max_len as u32,
        })
    }

    pub(crate) fn parse(r: &mut BitReader, alphabet_size: u32) -> Result<Self> {
        if alphabet_size == 1 {
            return Ok(Self::single(0));
        }
        if alphabet_size > 1 << MAX_BITS {
            return Err(invalid());
        }
        let hskip = r.read(2)?;
        if hskip == 1 {
            Self::parse_simple(r, alphabet_size)
        } else {
            Self::parse_complex(r, alphabet_size, hskip)
        }
    }

    fn parse_simple(r: &mut BitReader, alphabet_size: u32) -> Result<Self> {
        let alphabet_bits = alphabet_size.next_power_of_two().trailing_zeros();
        let nsym = r.read(2)? + 1;
        let mut symbols = Vec::new();
        for _ in 0..nsym {
            let s = r.read(alphabet_bits)?;
            if s >= alphabet_size {
                return Err(invalid());
            }
            symbols.push(s as usize);
        }
        let lengths: &[u8] = match nsym {
            1 => return Ok(Self::single(symbols[0] as u16)),
            2 => &[1, 1],
            3 => &[1, 2, 2],
            _ => {
                if r.read_bool()? {
                    &[1, 2, 3, 3]
                } else {
                    &[2, 2, 2, 2]
                }
            }
        };
        let mut code_lengths = vec![0u8; alphabet_size as usize];
        for (&s, &l) in symbols.iter().zip(lengths) {
            if code_lengths[s] != 0 {
                return Err(invalid());
            }
            code_lengths[s] = l;
        }
        Self::from_lengths(&code_lengths)
    }

    fn parse_complex(r: &mut BitReader, alphabet_size: u32, hskip: u32) -> Result<Self> {
        const ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let mut cl_lengths = [0u8; 18];
        let mut acc = 0u32;
        let mut nonzero = 0;
        let mut nonzero_symbol = 0usize;
        for &idx in ORDER.iter().skip(hskip as usize) {
            let base = [0u8, 4, 3, 8][r.read(2)? as usize];
            let len = if base == 8 {
                if r.read_bool()? {
                    if r.read_bool()? { 5 } else { 1 }
                } else {
                    2
                }
            } else {
                base
            };
            cl_lengths[idx] = len;
            if len != 0 {
                nonzero += 1;
                nonzero_symbol = idx;
                acc += 32 >> len;
                if acc == 32 {
                    break;
                }
                if acc > 32 {
                    return Err(invalid());
                }
            }
        }
        let cl_code = if nonzero == 1 {
            Self::single(nonzero_symbol as u16)
        } else if acc != 32 {
            return Err(invalid());
        } else {
            Self::from_lengths(&cl_lengths)?
        };

        let mut lengths = vec![0u8; alphabet_size as usize];
        let mut acc = 0u32;
        let mut prev_symbol = 8u32;
        let mut last_nonzero = 8u8;
        let mut last_repeat = 0usize;
        let mut repeat_count = 0usize;
        let mut repeat_value = 0u8;
        for len in &mut lengths {
            if repeat_count > 0 {
                *len = repeat_value;
                repeat_count -= 1;
            } else {
                let symbol = cl_code.read_symbol(r);
                match symbol {
                    0 => {}
                    1..=15 => {
                        *len = symbol as u8;
                        last_nonzero = symbol as u8;
                    }
                    16 => {
                        repeat_count = r.read(2)? as usize + 3;
                        if prev_symbol == 16 {
                            repeat_count += last_repeat * 3 - 8;
                            last_repeat += repeat_count;
                        } else {
                            last_repeat = repeat_count;
                        }
                        repeat_value = last_nonzero;
                        *len = repeat_value;
                        repeat_count -= 1;
                    }
                    _ => {
                        repeat_count = r.read(3)? as usize + 3;
                        if prev_symbol == 17 {
                            repeat_count += last_repeat * 7 - 16;
                            last_repeat += repeat_count;
                        } else {
                            last_repeat = repeat_count;
                        }
                        repeat_value = 0;
                        *len = 0;
                        repeat_count -= 1;
                    }
                }
                prev_symbol = symbol;
            }
            if *len != 0 {
                acc += 1 << (MAX_BITS - *len as usize);
                if acc > 1 << MAX_BITS {
                    return Err(invalid());
                }
                if acc == 1 << MAX_BITS && repeat_count == 0 {
                    break;
                }
            }
        }
        if acc != 1 << MAX_BITS || repeat_count > 0 {
            return Err(invalid());
        }
        Self::from_lengths(&lengths)
    }

    #[inline]
    pub(crate) fn read_symbol(&self, r: &mut BitReader) -> u32 {
        let (symbol, len) = self.table[r.peek(self.max_len) as usize];
        r.consume(u32::from(len));
        u32::from(symbol)
    }

    pub(crate) fn single_symbol(&self) -> Option<u32> {
        (self.max_len == 0).then(|| u32::from(self.table[0].0))
    }
}
