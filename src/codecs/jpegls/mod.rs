//! JPEG-LS (ITU-T T.87), own code: lossless and near-lossless, 2 to 16 bits, 1 to 4 components, interleave none, line
//! and sample (three components), preset parameters. The encoder writes line-interleaved scans like CharLS, or one scan per component on request.

mod coder;
mod decode;
mod encode;

pub(crate) use decode::decode;

use crate::{Error, Image, Result};

const CODEC: &str = "jpeg-ls";

pub(crate) fn encode(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Line)
}

/// One scan per component instead of one line-interleaved scan.
pub(crate) fn encode_separate_scans(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Separate)
}

/// One scan with the three components interleaved sample by sample.
pub(crate) fn encode_sample_interleaved(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Sample)
}

fn corrupt(m: impl std::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}
