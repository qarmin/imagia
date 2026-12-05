//! JPEG XL decoder of our own, written step by step; `jxl.rs` keeps using jxl-oxide until this one is complete.
//!
//! Steps done: bit reader, container, image header, entropy coding (ANS, prefix codes, hybrid uint, LZ77, context maps, permutations), ICC stream, frame header and TOC, modular MA tree and channel decoding with predictors. Next: modular transforms (RCT, palette, squeeze), modular header and image/group assembly, then, VarDCT, restoration filters, frame assembly.

mod ans;
mod bitreader;
mod container;
mod entropy;
mod frame;
mod headers;
mod icc;
mod modular;
mod prefix;

use crate::Result;
use bitreader::BitReader;
use headers::ImageHeader;

/// Everything before the first frame: image header and the embedded ICC profile.
pub(crate) struct Preamble {
    pub header: ImageHeader,
    pub icc: Option<Vec<u8>>,
}

/// Reads the preamble; `r` starts right after the 0xFF0A signature and ends at the first frame (byte aligned).
fn read_preamble(r: &mut BitReader) -> Result<Preamble> {
    let header = ImageHeader::parse(r)?;
    let icc = if header.metadata.colour.want_icc {
        Some(icc::decode(&icc::read_stream(r)?)?)
    } else {
        None
    };
    r.zero_pad_to_byte()?;
    Ok(Preamble { header, icc })
}

/// Preamble of the first codestream in `bytes` (container or bare).
pub(crate) fn read_header(bytes: &[u8]) -> Result<Preamble> {
    let stream = container::codestream(bytes)?;
    let body = stream
        .strip_prefix(&[0xFF, 0x0A])
        .ok_or_else(|| crate::Error::corrupt("jxl", "missing codestream signature"))?;
    read_preamble(&mut BitReader::new(body))
}
