//! JPEG XL decoder of our own, written step by step; `jxl.rs` keeps using jxl-oxide until this one is complete.
//!
//! Steps done: bit reader, container, image header. Next: ICC profile stream and entropy coding (ANS, prefix codes, hybrid uint), then modular, frame header and TOC, VarDCT, restoration filters, frame assembly.

mod bitreader;
mod container;
mod headers;

use crate::Result;
use bitreader::BitReader;
use headers::ImageHeader;

/// Image header of the first codestream in `bytes` (container or bare).
pub(crate) fn read_header(bytes: &[u8]) -> Result<ImageHeader> {
    let stream = container::codestream(bytes)?;
    let body = stream
        .strip_prefix(&[0xFF, 0x0A])
        .ok_or_else(|| crate::Error::corrupt("jxl", "missing codestream signature"))?;
    let mut reader = BitReader::new(body);
    ImageHeader::parse(&mut reader)
}
