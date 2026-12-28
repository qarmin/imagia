//! TIFF LZW: MSB-first codes of 9 to 12 bits, clear 256, end 257, the width grows one code early. Streams of the old
//! libtiff variant (first byte 0, low bit of the second set) are LSB-first and the width grows without the early step.

use crate::{Error, Result, prelude::*};

fn bad() -> Error {
    Error::corrupt("tiff", "bad LZW code")
}

/// Every table entry is the string of its prefix code plus the first byte of the next string, so it sits contiguously
/// in the output at `offsets[code]` and is expanded with one copy.
pub(super) fn decode(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    match decode_partial(data, expected) {
        (out, None) => Ok(out),
        (_, Some(damage)) => Err(damage),
    }
}

/// What the stream gives before its first bad code, and the error of that code.
pub(super) fn decode_partial(data: &[u8], expected: usize) -> (Vec<u8>, Option<Error>) {
    const MAX_STRING: usize = 4096;
    let mut out = vec![0u8; expected + MAX_STRING];
    let mut pos = 0usize;
    let old = data.len() >= 2 && data[0] == 0 && data[1] & 1 == 1;
    #[allow(clippy::large_stack_arrays)]
    let mut offsets = [0usize; 4096];
    #[allow(clippy::large_stack_arrays)]
    let mut lengths = [0u16; 4096];
    let (mut bits, mut count, mut at) = (0u32, 0u32, 0usize);
    let (mut width, mut next) = (9u32, 258usize);
    let mut previous = None::<(usize, usize)>;
    while pos < expected {
        while count < width {
            let Some(&b) = data.get(at) else {
                out.truncate(pos);
                return (out, None);
            };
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
        let Some((prev, prev_start)) = previous else {
            if code > 255 {
                out.truncate(pos.min(expected));
                return (out, Some(bad()));
            }
            out[pos] = code as u8;
            previous = Some((code, pos));
            pos += 1;
            continue;
        };
        let start = pos;
        if code < 256 {
            out[pos] = code as u8;
            pos += 1;
        } else if code < next {
            let l = usize::from(lengths[code]);
            let o = offsets[code];
            out.copy_within(o..o + l, pos);
            pos += l;
        } else if code == next {
            let l = if prev < 256 { 1 } else { usize::from(lengths[prev]) };
            out.copy_within(prev_start..prev_start + l, pos);
            out[pos + l] = out[pos];
            pos += l + 1;
        } else {
            out.truncate(pos.min(expected));
            return (out, Some(bad()));
        }
        if next < 4096 {
            offsets[next] = prev_start;
            lengths[next] = if prev < 256 { 2 } else { lengths[prev] + 1 };
            next += 1;
            let early = usize::from(!old);
            width = match next + early {
                0..512 => 9,
                512..1024 => 10,
                1024..2048 => 11,
                _ => 12,
            };
        }
        previous = Some((code, start));
    }
    out.truncate(expected);
    (out, None)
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
