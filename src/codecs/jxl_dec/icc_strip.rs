//! Removes the embedded ICC profile from a codestream: the colour encoding becomes sRGB (or gray with the sRGB curve).

use super::{
    bitreader::BitReader,
    headers::{ImageHeader, colour_space},
    icc,
};
use crate::{Error, Result, prelude::*};

const SIGNATURE: [u8; 2] = [0xFF, 0x0A];

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn put(&mut self, n: u32, value: u32) {
        for i in 0..n {
            if self.used == 0 {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |= ((value >> i & 1) as u8) << self.used;
            self.used = (self.used + 1) & 7;
        }
    }

    fn copy(&mut self, data: &[u8], range: core::ops::Range<usize>) {
        for at in range {
            self.put(1, u32::from(data[at >> 3] >> (at & 7) & 1));
        }
    }
}

/// The codestream without its ICC profile, `None` when it has none.
pub(crate) fn strip(codestream: &[u8]) -> Result<Option<Vec<u8>>> {
    let body = codestream
        .strip_prefix(&SIGNATURE)
        .ok_or_else(|| Error::corrupt("jxl", "missing codestream signature").with_kind(crate::ErrorKind::BadHeader))?;
    let mut reader = BitReader::new(body);
    let header = ImageHeader::parse(&mut reader)?;
    if !header.metadata.colour.want_icc {
        return Ok(None);
    }
    let header_end = reader.bit_position();
    icc::read_stream(&mut reader)?;
    reader.zero_pad_to_byte()?;
    let span = header.metadata.colour_span.clone();
    let mut out = Bits::default();
    out.copy(body, 0..span.start);
    if header.metadata.colour.colour_space == colour_space::GRAY {
        out.put(1, 0); // not all_default
        out.put(1, 0); // no ICC
        out.put(2, 1); // gray
        out.put(2, 1); // D65
        out.put(1, 0); // no gamma
        out.put(2, 2); // transfer function: 4 bits plus 2
        out.put(4, 13 - 2); // sRGB
        out.put(2, 1); // relative intent
    } else {
        out.put(1, 1); // all_default: sRGB
    }
    out.copy(body, span.end..header_end);
    let mut bytes = SIGNATURE.to_vec();
    bytes.extend_from_slice(&out.bytes);
    bytes.extend_from_slice(reader.remaining_bytes());
    Ok(Some(bytes))
}
