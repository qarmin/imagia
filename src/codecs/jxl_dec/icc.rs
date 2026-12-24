//! Embedded ICC profile of a JPEG XL file: the entropy coded predictor stream and its expansion into a profile.

use super::{bitreader::BitReader, entropy::Decoder};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";
const MAX_SIZE: u64 = 1 << 28;

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

pub(crate) fn context(idx: usize, b1: u8, b2: u8) -> usize {
    if idx <= 128 {
        return 0;
    }
    let p1 = match b1 {
        b'a'..=b'z' | b'A'..=b'Z' => 0,
        b'0'..=b'9' | b'.' | b',' => 1,
        0..=1 => 2 + b1 as usize,
        2..=15 => 4,
        241..=254 => 5,
        255 => 6,
        _ => 7,
    };
    let p2 = match b2 {
        b'a'..=b'z' | b'A'..=b'Z' => 0,
        b'0'..=b'9' | b'.' | b',' => 1,
        0..=15 => 2,
        241..=255 => 3,
        _ => 4,
    };
    1 + p1 + 8 * p2
}

struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bytes<'_> {
    fn byte(&mut self) -> Result<u8> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or_else(|| bad("ICC stream is too short").with_kind(crate::ErrorKind::Truncated))?;
        self.pos += 1;
        Ok(b)
    }

    fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        let mut shift = 0;
        while shift < 63 {
            let b = self.byte()?;
            value |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        Ok(value)
    }
}

/// Reads the entropy coded stream (`enc_size`, then the symbols) and returns the still encoded bytes.
pub(crate) fn read_stream(r: &mut BitReader) -> Result<Vec<u8>> {
    let size = r.read_u64()?;
    if size > MAX_SIZE {
        return Err(bad("encoded ICC profile is too large"));
    }
    let size = size as usize;
    let mut decoder = Decoder::parse(r, 41)?;
    decoder.begin(r)?;
    let mut encoded = Vec::with_capacity(size.min(1 << 16));
    let (mut b1, mut b2) = (0u8, 0u8);
    for idx in 0..size {
        let symbol = decoder.read(r, context(idx, b1, b2), 0)?;
        if symbol >= 256 {
            return Err(bad("ICC symbol out of range"));
        }
        if r.overrun() {
            return Err(bad("truncated ICC stream").with_kind(crate::ErrorKind::Truncated));
        }
        encoded.push(symbol as u8);
        b2 = b1;
        b1 = symbol as u8;
        if idx == 17usize.min(size - 1) {
            let mut head = Bytes { data: &encoded, pos: 0 };
            let output_size = head.varint();
            let commands_size = head.varint();
            if let (Ok(output), Ok(commands)) = (output_size, commands_size)
                && (output > MAX_SIZE || head.pos as u64 + commands > size as u64 || output + 65536 < size as u64)
            {
                return Err(bad("invalid ICC stream header").with_kind(crate::ErrorKind::BadHeader));
            }
        }
    }
    decoder.finalize(r)?;
    Ok(encoded)
}

pub(crate) fn predict_header(idx: usize, output_size: u32, header: &[u8]) -> u8 {
    match idx {
        0..=3 => output_size.to_be_bytes()[idx],
        8 => 4,
        12..=23 => b"mntrRGB XYZ "[idx - 12],
        36..=39 => b"acsp"[idx - 36],
        41 | 42 if header[40] == b'A' => b'P',
        43 if header[40] == b'A' => b'L',
        41 if header[40] == b'M' => b'S',
        42 if header[40] == b'M' => b'F',
        43 if header[40] == b'M' => b'T',
        42 if header[40] == b'S' && header[41] == b'G' => b'I',
        43 if header[40] == b'S' && header[41] == b'G' => b' ',
        42 if header[40] == b'S' && header[41] == b'U' => b'N',
        43 if header[40] == b'S' && header[41] == b'U' => b'W',
        70 => 246,
        71 => 214,
        73 => 1,
        78 => 211,
        79 => 45,
        80..=83 => header[4 + idx - 80],
        _ => 0,
    }
}

fn shuffle2(bytes: &[u8]) -> Vec<u8> {
    let height = bytes.len() / 2;
    let odd = bytes.len() % 2;
    let mut out = Vec::with_capacity(bytes.len());
    for i in 0..height {
        out.push(bytes[i]);
        out.push(bytes[i + height + odd]);
    }
    if odd != 0 {
        out.push(bytes[height]);
    }
    out
}

fn shuffle4(bytes: &[u8]) -> Vec<u8> {
    let len = bytes.len();
    let step = len / 4;
    let wide = len % 4;
    let mut out = Vec::with_capacity(len);
    for i in 0..step {
        let mut base = i;
        for _ in 0..wide {
            out.push(bytes[base]);
            base += step + 1;
        }
        for _ in wide..4 {
            out.push(bytes[base]);
            base += step;
        }
    }
    for i in 1..=wide {
        out.push(bytes[(step + 1) * i - 1]);
    }
    out
}

const COMMON_TAGS: [&[u8; 4]; 19] = [
    b"rTRC", b"rXYZ", b"cprt", b"wtpt", b"bkpt", b"rXYZ", b"gXYZ", b"bXYZ", b"kXYZ", b"rTRC", b"gTRC", b"bTRC",
    b"kTRC", b"chad", b"desc", b"chrm", b"dmnd", b"dmdd", b"lumi",
];

const COMMON_DATA: [&[u8; 4]; 8] = [b"XYZ ", b"desc", b"text", b"mluc", b"para", b"curv", b"sf32", b"gbd "];

fn take<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if n > data.len() {
        return Err(bad("ICC data stream is too short").with_kind(crate::ErrorKind::Truncated));
    }
    let (head, tail) = data.split_at(n);
    *data = tail;
    Ok(head)
}

/// Expands the encoded stream into the ICC profile.
pub(crate) fn decode(stream: &[u8]) -> Result<Vec<u8>> {
    let mut head = Bytes { data: stream, pos: 0 };
    let output_size = head.varint()?;
    let commands_size = head.varint()?;
    if output_size > MAX_SIZE || head.pos as u64 + commands_size > stream.len() as u64 {
        return Err(bad("invalid ICC stream header").with_kind(crate::ErrorKind::BadHeader));
    }
    let (commands, data) = stream[head.pos..].split_at(commands_size as usize);
    let header_size = output_size.min(128) as usize;
    let mut data = data;
    let header = take(&mut data, header_size)?;
    let mut out = Vec::with_capacity(output_size as usize);
    for (idx, &e) in header.iter().enumerate() {
        out.push(predict_header(idx, output_size as u32, header).wrapping_add(e));
    }
    if output_size <= 128 {
        return Ok(out);
    }
    let mut commands = Bytes { data: commands, pos: 0 };

    let tag_count = commands.varint()?;
    if let Some(num_tags) = tag_count.checked_sub(1) {
        if (output_size - 128) / 12 < num_tags {
            return Err(bad("too many ICC tags"));
        }
        let num_tags = num_tags as u32;
        out.extend_from_slice(&num_tags.to_be_bytes());
        let mut prev_start = num_tags * 12 + 128;
        let mut prev_size = 0u32;
        loop {
            let Ok(command) = commands.byte() else {
                return Ok(out);
            };
            let code = command & 63;
            let tag: [u8; 4] = match code {
                0 => break,
                1 => take(&mut data, 4)?.try_into().expect("4 bytes"),
                2..=20 => *COMMON_TAGS[usize::from(code - 2)],
                _ => return Err(bad("invalid ICC tag code")),
            };
            let start = if command & 64 == 0 {
                prev_start.wrapping_add(prev_size)
            } else {
                commands.varint()? as u32
            };
            let size = if command & 128 != 0 {
                commands.varint()? as u32
            } else if matches!(
                &tag,
                b"rXYZ" | b"gXYZ" | b"bXYZ" | b"kXYZ" | b"wtpt" | b"bkpt" | b"lumi"
            ) {
                20
            } else {
                prev_size
            };
            if u64::from(start) + u64::from(size) > output_size {
                return Err(bad("ICC tag outside of the profile"));
            }
            prev_start = start;
            prev_size = size;
            out.extend_from_slice(&tag);
            out.extend_from_slice(&start.to_be_bytes());
            out.extend_from_slice(&size.to_be_bytes());
            if code == 2 {
                for name in [b"gTRC", b"bTRC"] {
                    out.extend_from_slice(name);
                    out.extend_from_slice(&start.to_be_bytes());
                    out.extend_from_slice(&size.to_be_bytes());
                }
            } else if code == 3 {
                for (i, name) in [b"gXYZ", b"bXYZ"].into_iter().enumerate() {
                    out.extend_from_slice(name);
                    out.extend_from_slice(&start.wrapping_add(size.wrapping_mul(i as u32 + 1)).to_be_bytes());
                    out.extend_from_slice(&size.to_be_bytes());
                }
            }
        }
    }

    while let Ok(command) = commands.byte() {
        match command {
            1 => {
                let n = commands.varint()? as usize;
                out.extend_from_slice(take(&mut data, n)?);
            }
            2 | 3 => {
                let n = commands.varint()? as usize;
                let bytes = take(&mut data, n)?;
                out.extend(if command == 2 { shuffle2(bytes) } else { shuffle4(bytes) });
            }
            4 => {
                let flags = commands.byte()?;
                let width = usize::from(flags & 3) + 1;
                let order = usize::from((flags >> 2) & 3);
                if width == 3 || order == 3 {
                    return Err(bad("invalid ICC predictor"));
                }
                let stride = if flags & 16 == 0 {
                    width
                } else {
                    let s = commands.varint()? as usize;
                    if s < width {
                        return Err(bad("ICC stride below width"));
                    }
                    s
                };
                if stride.saturating_mul(4) >= out.len() {
                    return Err(bad("ICC stride beyond the output"));
                }
                let n = commands.varint()? as usize;
                let raw = take(&mut data, n)?;
                let shuffled;
                let bytes = match width {
                    2 => {
                        shuffled = shuffle2(raw);
                        &shuffled[..]
                    }
                    4 => {
                        shuffled = shuffle4(raw);
                        &shuffled[..]
                    }
                    _ => raw,
                };
                for i in (0..n).step_by(width) {
                    let mut prev = [0u32; 3];
                    for (j, p) in prev[..=order].iter_mut().enumerate() {
                        let offset = out.len() - stride * (j + 1);
                        let mut word = [0u8; 4];
                        word[4 - width..].copy_from_slice(&out[offset..offset + width]);
                        *p = u32::from_be_bytes(word);
                    }
                    let predicted = match order {
                        0 => prev[0],
                        1 => prev[0].wrapping_mul(2).wrapping_sub(prev[1]),
                        _ => prev[0].wrapping_sub(prev[1]).wrapping_mul(3).wrapping_add(prev[2]),
                    };
                    for j in 0..width.min(n - i) {
                        let value = u32::from(bytes[i + j]).wrapping_add(predicted >> (8 * (width - 1 - j)));
                        out.push(value as u8);
                    }
                }
            }
            10 => {
                out.extend_from_slice(b"XYZ \0\0\0\0");
                out.extend_from_slice(take(&mut data, 12)?);
            }
            16..=23 => {
                out.extend_from_slice(COMMON_DATA[usize::from(command) - 16]);
                out.extend_from_slice(&[0; 4]);
            }
            _ => return Err(bad("invalid ICC command")),
        }
    }
    if out.len() as u64 != output_size {
        return Err(bad("decoded ICC size mismatch"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contexts_follow_the_byte_classes() {
        assert_eq!(context(0, b'a', b'a'), 0);
        assert_eq!(context(129, b'a', b'a'), 1);
        assert_eq!(context(129, b'1', b'a'), 2);
        assert_eq!(context(129, 255, 255), 1 + 6 + 8 * 3);
        assert_eq!(context(129, 200, 200), 1 + 7 + 8 * 4);
    }

    #[test]
    fn shuffles_interleave_the_halves() {
        assert_eq!(shuffle2(&[1, 2, 3, 4]), vec![1, 3, 2, 4]);
        assert_eq!(shuffle2(&[1, 2, 3, 4, 5]), vec![1, 4, 2, 5, 3]);
        assert_eq!(shuffle4(&[1, 2, 3, 4, 5, 6, 7, 8]), vec![1, 3, 5, 7, 2, 4, 6, 8]);
    }

    #[test]
    fn a_header_only_profile_decodes_from_zero_residuals() {
        // output_size 40, no commands, then 40 header residual bytes (all zero): predicted bytes only
        let mut stream = vec![40, 0];
        stream.extend(core::iter::repeat_n(0, 40));
        let profile = decode(&stream).unwrap();
        assert_eq!(profile.len(), 40);
        assert_eq!(&profile[0..4], &[0, 0, 0, 40]);
        assert_eq!(profile[8], 4);
        assert_eq!(&profile[12..24], b"mntrRGB XYZ ");
        assert_eq!(&profile[36..40], b"acsp");
    }

    #[test]
    fn a_literal_data_command_appends_the_bytes() {
        // output 130: 128 header bytes, tag count varint 0 (no tag table), command 1 with 2 literal bytes
        let commands = [0u8, 1, 2];
        let mut stream = vec![0x82, 0x01, commands.len() as u8];
        stream.extend_from_slice(&commands);
        stream.extend(core::iter::repeat_n(0, 128));
        stream.extend_from_slice(&[7, 9]);
        let profile = decode(&stream).unwrap();
        assert_eq!(profile.len(), 130);
        assert_eq!(&profile[128..], &[7, 9]);
    }
}
