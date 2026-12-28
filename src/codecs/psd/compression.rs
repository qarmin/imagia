//! `PackBits` rows, ZIP planes and their prediction.

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags},
};

use super::CODEC;
use crate::{Error, Result, prelude::*};

pub(super) fn packbits(src: &[u8], out: &mut Vec<u8>, wanted: usize) -> Result<()> {
    let start = out.len();
    let mut at = 0;
    while out.len() - start < wanted {
        let n = *src
            .get(at)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?
            as i8;
        at += 1;
        if n >= 0 {
            let run = src
                .get(at..at + n as usize + 1)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?;
            out.extend_from_slice(run);
            at += n as usize + 1;
        } else if n != -128 {
            let v = *src
                .get(at)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row").with_kind(crate::ErrorKind::Truncated))?;
            at += 1;
            out.resize(out.len() + (1 - i16::from(n)) as usize, v);
        }
    }
    out.truncate(start + wanted);
    Ok(())
}

/// Up to `size` bytes of ZIP data: one zlib stream over all planes, or a stream per channel as `ImageMagick` writes.
pub(super) fn inflate_planes(mut data: &[u8], size: usize) -> (Vec<u8>, TINFLStatus) {
    let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let mut out = vec![0; size];
    let mut filled = 0;
    loop {
        let (status, consumed, written) = decompress(&mut DecompressorOxide::new(), data, &mut out[filled..], 0, flags);
        filled += written;
        data = &data[consumed..];
        if status != TINFLStatus::Done || filled == size || data.is_empty() {
            out.truncate(filled);
            return (out, status);
        }
    }
}

/// ZIP with prediction: every row holds differences to the sample on its left (bytes for 8 bits, big-endian words for
/// 16); 32-bit rows are byte differences over the whole row, whose bytes are stored as four planes (most significant
/// bytes of all samples first).
pub(super) fn undo_prediction(planes: &mut [u8], width: usize, bps: usize) {
    let mut shuffled = vec![0u8; if bps == 4 { width * 4 } else { 0 }];
    for row in planes.chunks_exact_mut(width * bps) {
        match bps {
            1 => {
                for i in 1..width {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
            }
            2 => {
                for i in 1..width {
                    let sum = u16::from_be_bytes([row[2 * i], row[2 * i + 1]])
                        .wrapping_add(u16::from_be_bytes([row[2 * i - 2], row[2 * i - 1]]));
                    row[2 * i..2 * i + 2].copy_from_slice(&sum.to_be_bytes());
                }
            }
            _ => {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
                shuffled.copy_from_slice(row);
                for x in 0..width {
                    for byte in 0..4 {
                        row[4 * x + byte] = shuffled[byte * width + x];
                    }
                }
            }
        }
    }
}

pub(super) fn packbits_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 && !(i + 1 < row.len() && row[i] == row[i + 1]) {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
}
