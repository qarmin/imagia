//! TIFF LZW: MSB-first codes of 9 to 12 bits, clear 256, end 257, the width grows one code early. Streams of the old
//! libtiff variant (first byte 0, low bit of the second set) are LSB-first and the width grows without the early step.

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
    let old = data.len() >= 2 && data[0] == 0 && data[1] & 1 == 1;
    let mut prefix = vec![0u16; 4096];
    let mut suffix: Vec<u8> = (0..=255).chain(std::iter::repeat_n(0, 4096 - 256)).collect();
    let (mut bits, mut count, mut at) = (0u32, 0u32, 0usize);
    let (mut width, mut next, mut previous) = (9u32, 258usize, None::<usize>);
    let mut reversed = Vec::new();
    while out.len() < expected {
        while count < width {
            let Some(&b) = data.get(at) else { return Ok(out) };
            bits = if old {
                bits | u32::from(b) << count
            } else {
                (bits << 8) | u32::from(b)
            };
            count += 8;
            at += 1;
        }
        let code = if old {
            let code = (bits & ((1 << width) - 1)) as usize;
            bits >>= width;
            count -= width;
            code
        } else {
            count -= width;
            ((bits >> count) & ((1 << width) - 1)) as usize
        };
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
            let early = usize::from(!old);
            width = match next + early {
                0..512 => 9,
                512..1024 => 10,
                1024..2048 => 11,
                _ => 12,
            };
        }
        previous = Some(code);
    }
    out.truncate(expected);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::decode;

    fn old_style_literals(data: &[u8]) -> Vec<u8> {
        let (mut out, mut acc, mut count) = (Vec::new(), 0u32, 0u32);
        let mut put = |code: u32, width: u32| {
            acc |= code << count;
            count += width;
            while count >= 8 {
                out.push(acc as u8);
                acc >>= 8;
                count -= 8;
            }
        };
        put(256, 9);
        let (mut width, mut next, mut first) = (9, 258usize, true);
        for &b in data {
            put(u32::from(b), width);
            if first {
                first = false;
            } else {
                next += 1;
                width = match next {
                    0..512 => 9,
                    512..1024 => 10,
                    _ => 11,
                };
            }
        }
        put(257, width);
        if count > 0 {
            out.push(acc as u8);
        }
        out
    }

    #[test]
    fn old_style_streams_are_decoded() {
        let data: Vec<u8> = (0..1500u32).map(|i| (i * 31 % 251) as u8).collect();
        let stream = old_style_literals(&data);
        assert_eq!(&stream[..2], &[0, 1]);
        assert_eq!(decode(&stream, data.len()).unwrap(), data);
    }
}
