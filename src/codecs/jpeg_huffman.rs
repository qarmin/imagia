//! Huffman table generation shared by the lossy and lossless JPEG encoders.

use crate::{Error, Result, prelude::*};

/// `jchuff.c` `jpeg_gen_optimal_table`: code lengths (`bits`, counts per length 1..=16) and the symbols in code order for
/// the given symbol counts; the reserved pseudo-symbol `counts.len()` keeps the all-ones code unused.
pub(crate) fn optimal_table(counts: &[i64]) -> Result<([u8; 16], Vec<u8>)> {
    let bail = |what: &str| Error::unsupported("jpeg", format!("Huffman table: {what}"));
    const MAX_CLEN: usize = 32;
    const HUGE: i64 = 1_000_000_001;
    let mut freq: Vec<i64> = counts.to_vec();
    freq.push(1);
    let symbols = freq.len();
    let nz_index: Vec<usize> = (0..symbols).filter(|&i| freq[i] != 0).collect();
    let mut freq: Vec<i64> = nz_index.iter().map(|&i| freq[i]).collect();
    let n = nz_index.len();
    let mut codesize = vec![0_usize; n];
    let mut others: Vec<Option<usize>> = vec![None; n];
    loop {
        let (mut c1, mut c2) = (None::<usize>, None::<usize>);
        let (mut v, mut v2) = (1_000_000_000_i64, 1_000_000_000_i64);
        for (i, &f) in freq.iter().enumerate() {
            if f <= v2 {
                if f <= v {
                    c2 = c1;
                    v2 = v;
                    v = f;
                    c1 = Some(i);
                } else {
                    v2 = f;
                    c2 = Some(i);
                }
            }
        }
        let (Some(mut c1), Some(mut c2)) = (c1, c2) else {
            break;
        };
        freq[c1] += freq[c2];
        freq[c2] = HUGE;
        codesize[c1] += 1;
        while let Some(next) = others[c1] {
            c1 = next;
            codesize[c1] += 1;
        }
        others[c1] = Some(c2);
        codesize[c2] += 1;
        while let Some(next) = others[c2] {
            c2 = next;
            codesize[c2] += 1;
        }
    }
    let mut bits = [0_u32; MAX_CLEN + 1];
    for &size in &codesize {
        if size > MAX_CLEN {
            return Err(bail("code length overflow"));
        }
        bits[size] += 1;
    }
    let mut bit_pos = [0_usize; MAX_CLEN + 1];
    let mut p = 0;
    for i in 1..=MAX_CLEN {
        bit_pos[i] = p;
        p += bits[i] as usize;
    }
    let mut i = MAX_CLEN;
    while i > 16 {
        while bits[i] > 0 {
            let mut j = i - 2;
            while bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
        i -= 1;
    }
    while bits[i] == 0 {
        i -= 1;
    }
    bits[i] -= 1;
    let mut values = vec![0_u8; n];
    for (k, &size) in codesize.iter().enumerate() {
        values[bit_pos[size]] = u8::try_from(nz_index[k]).unwrap_or(u8::MAX);
        bit_pos[size] += 1;
    }
    let used: u32 = bits[1..=16].iter().sum();
    values.truncate(used as usize);
    let mut out_bits = [0_u8; 16];
    for (slot, &count) in out_bits.iter_mut().zip(&bits[1..=16]) {
        *slot = u8::try_from(count).map_err(|_| bail("count overflow"))?;
    }
    Ok((out_bits, values))
}
