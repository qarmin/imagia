//! JPEG-LS (ITU-T T.87), own code: lossless and near-lossless, 2 to 16 bits, 1 to 4 components, interleave none, line
//! and sample (three components), preset parameters. The encoder writes line-interleaved scans like `CharLS`, or one scan per component on request.

use crate::prelude::*;

mod coder;
mod decode;
mod encode;

pub(crate) use decode::decode;

use crate::{Error, Image, Result};

const CODEC: &str = "jpeg-ls";

pub(crate) fn encode(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Line, &encode::Extras::default())
}

/// Line-interleaved scan with a restart marker after every `rows` rows (contexts and the first-row neighbours reset).
pub(crate) fn encode_restart(image: &Image, near: u8, rows: u16) -> Result<Vec<u8>> {
    let extras = encode::Extras {
        restart_rows: usize::from(rows),
        ..Default::default()
    };
    encode::encode(image, i32::from(near), encode::Ilv::Line, &extras)
}

/// RGB image with the HP1, HP2 or HP3 colour transform (an APP8 `mrfx` segment tells the decoder).
pub(crate) fn encode_hp(image: &Image, near: u8, transform: u8) -> Result<Vec<u8>> {
    if !(1..=3).contains(&transform) || image.channels() != 3 || near != 0 {
        return Err(Error::unsupported(
            CODEC,
            "HP colour transforms need a lossless RGB image and a transform 1 to 3",
        ));
    }
    let extras = encode::Extras {
        hp_transform: transform,
        ..Default::default()
    };
    encode::encode(image, i32::from(near), encode::Ilv::Line, &extras)
}

/// One scan per component instead of one line-interleaved scan.
pub(crate) fn encode_separate_scans(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(
        image,
        i32::from(near),
        encode::Ilv::Separate,
        &encode::Extras::default(),
    )
}

/// One scan with the three components interleaved sample by sample.
pub(crate) fn encode_sample_interleaved(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Sample, &encode::Extras::default())
}

/// Lossless scan of palette indices with a mapping table (LSE types 2 and 3) that the decoder applies to every
/// component; the table's entries become the samples (8 bit when all fit, else 16 bit).
pub(crate) fn encode_mapped(indices: &Image, table: &[u16]) -> Result<Vec<u8>> {
    if table.is_empty() || table.len() > 65535 {
        return Err(Error::unsupported(CODEC, "mapping table needs 1 to 65535 entries"));
    }
    let extras = encode::Extras {
        table: table.to_vec(),
        ..Default::default()
    };
    encode::encode(indices, 0, encode::Ilv::Line, &extras)
}

/// Point transform: the `shift` low bits of every sample are dropped before coding (the scan's Al field), readers
/// shift the samples back up. Needs `shift < bits - 1`.
pub(crate) fn encode_point_transform(image: &Image, near: u8, shift: u8) -> Result<Vec<u8>> {
    let extras = encode::Extras {
        shift,
        ..Default::default()
    };
    encode::encode(image, i32::from(near), encode::Ilv::Line, &extras)
}

fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

/// HP colour transforms (HP1 to HP3, as `CharLS` and HP's LOCO-I write them) modulo `m` = 2^bits, the differences
/// biased by `m / 2`; HP3 stores (G + (B' + R') / 4 - m / 4, B', R').
pub(super) fn hp_forward(r: i32, g: i32, b: i32, m: i32, transform: u8) -> [i32; 3] {
    let md = |v: i32| v.rem_euclid(m);
    let bias = m / 2;
    match transform {
        1 => [md(r - g + bias), g, md(b - g + bias)],
        2 => [md(r - g + bias), g, md(b - ((r + g) >> 1) + bias)],
        _ => {
            let (v2, v3) = (md(b - g + bias), md(r - g + bias));
            [md(g + ((v2 + v3) >> 2) - m / 4), v2, v3]
        }
    }
}

pub(super) fn hp_inverse(v1: i32, v2: i32, v3: i32, m: i32, transform: u8) -> [i32; 3] {
    let md = |v: i32| v.rem_euclid(m);
    let bias = m / 2;
    match transform {
        1 => [md(v1 + v2 - bias), v2, md(v3 + v2 - bias)],
        2 => {
            let r = md(v1 + v2 - bias);
            [r, v2, md(v3 + ((r + v2) >> 1) - bias)]
        }
        _ => {
            let g = md(v1 - ((v3 + v2) >> 2) + m / 4);
            [md(v3 + g - bias), g, md(v2 + g - bias)]
        }
    }
}
