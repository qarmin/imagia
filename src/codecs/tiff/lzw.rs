//! TIFF LZW: MSB-first codes of 9 to 12 bits, clear 256, end 257, the width grows one code early.

use crate::{Error, Result};

fn bad() -> Error {
    Error::corrupt("tiff", "bad LZW code")
}

/// Appends the string of `code` to `reversed`, last byte first.
fn expand(mut code: usize, prefix: &[u16], suffix: &[u8], reversed: &mut Vec<u8>) {
    loop {
        reversed.push(suffix[code]);
        if code < 256 {
            return;
        }
        code = usize::from(prefix[code]);
    }
}

pub(super) fn decode(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut prefix = vec![0u16; 4096];
    let mut suffix: Vec<u8> = (0..=255).chain(std::iter::repeat_n(0, 4096 - 256)).collect();
    let (mut bits, mut count, mut at) = (0u32, 0u32, 0usize);
    let (mut width, mut next, mut previous) = (9u32, 258usize, None::<usize>);
    let mut reversed = Vec::new();
    while out.len() < expected {
        while count < width {
            let Some(&b) = data.get(at) else { return Ok(out) };
            bits = (bits << 8) | u32::from(b);
            count += 8;
            at += 1;
        }
        count -= width;
        let code = ((bits >> count) & ((1 << width) - 1)) as usize;
        match code {
            257 => break,
            256 => {
                (width, next, previous) = (9, 258, None);
                continue;
            }
            _ => {}
        }
        let Some(prev) = previous else {
            if code > 255 {
                return Err(bad());
            }
            out.push(code as u8);
            previous = Some(code);
            continue;
        };
        reversed.clear();
        if code < next {
            expand(code, &prefix, &suffix, &mut reversed);
        } else if code == next {
            let mut head = Vec::new();
            expand(prev, &prefix, &suffix, &mut head);
            reversed.push(head[head.len() - 1]);
            reversed.extend_from_slice(&head);
        } else {
            return Err(bad());
        }
        let first = reversed[reversed.len() - 1];
        out.extend(reversed.iter().rev());
        if next < 4096 {
            prefix[next] = prev as u16;
            suffix[next] = first;
            next += 1;
            width = match next {
                0..511 => 9,
                511..1023 => 10,
                1023..2047 => 11,
                _ => 12,
            };
        }
        previous = Some(code);
    }
    out.truncate(expected);
    Ok(out)
}
