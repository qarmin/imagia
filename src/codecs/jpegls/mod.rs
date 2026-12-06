//! JPEG-LS (ITU-T T.87), own code: lossless and near-lossless, 2 to 16 bits, 1 to 4 components, interleave none, line
//! and sample (three components), preset parameters. The encoder writes line-interleaved scans like CharLS, or one scan per component on request.

mod coder;
mod decode;
mod encode;

pub(crate) use decode::decode;

use crate::{Error, Image, Result};

const CODEC: &str = "jpeg-ls";

pub(crate) fn encode(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Line, encode::Extras::default())
}

/// Line-interleaved scan with a restart marker after every `rows` rows (contexts and the first-row neighbours reset).
pub(crate) fn encode_restart(image: &Image, near: u8, rows: u16) -> Result<Vec<u8>> {
    let extras = encode::Extras {
        restart_rows: usize::from(rows),
        ..Default::default()
    };
    encode::encode(image, i32::from(near), encode::Ilv::Line, extras)
}

/// RGB image with the HP1, HP2 or HP3 colour transform (an APP8 `mrfx` segment tells the decoder).
pub(crate) fn encode_hp(image: &Image, near: u8, transform: u8) -> Result<Vec<u8>> {
    if !(1..=3).contains(&transform) || image.channels() != 3 {
        return Err(Error::unsupported(
            CODEC,
            "HP colour transforms need an RGB image and a transform 1 to 3",
        ));
    }
    let extras = encode::Extras {
        hp_transform: transform,
        ..Default::default()
    };
    encode::encode(image, i32::from(near), encode::Ilv::Line, extras)
}

/// One scan per component instead of one line-interleaved scan.
pub(crate) fn encode_separate_scans(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Separate, encode::Extras::default())
}

/// One scan with the three components interleaved sample by sample.
pub(crate) fn encode_sample_interleaved(image: &Image, near: u8) -> Result<Vec<u8>> {
    encode::encode(image, i32::from(near), encode::Ilv::Sample, encode::Extras::default())
}

fn corrupt(m: impl std::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

/// HP colour transforms (HP1 to HP3) of the three components, modulo `m` = maxval + 1.
pub(super) fn hp_forward(r: i32, g: i32, b: i32, m: i32, transform: u8) -> [i32; 3] {
    let md = |v: i32| v.rem_euclid(m);
    match transform {
        1 => [md(r - g), g, md(b - g)],
        2 => [md(r - g), g, md(b - ((r + g) >> 1))],
        _ => {
            let (rr, bb) = (md(r - g), md(b - g));
            [rr, md(g + ((rr + bb) >> 2)), bb]
        }
    }
}

pub(super) fn hp_inverse(r: i32, g: i32, b: i32, m: i32, transform: u8) -> [i32; 3] {
    let md = |v: i32| v.rem_euclid(m);
    match transform {
        1 => [md(r + g), g, md(b + g)],
        2 => {
            let rr = md(r + g);
            [rr, g, md(b + ((rr + g) >> 1))]
        }
        _ => {
            let gg = md(g - ((r + b) >> 2));
            [md(r + gg), gg, md(b + gg)]
        }
    }
}
