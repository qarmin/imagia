//! JPEG 2000 through the own codec in `j2k_own` (decoder: all of T.800 part 1 incl. progression order changes, JP2 palette and
//! channel definitions; encoder: lossless reversible 5/3, one layer, MCT for RGB, raw codestreams as DICOM stores them).

use super::{
    DecodeOptions,
    j2k_own::{encoder::Profile, t1},
};
#[cfg(any(feature = "fuzzing", test))]
use crate::ColorType;
use crate::{Error, Image, Result, prelude::*};

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    super::j2k_own::decoder::decode(bytes, options)
}

/// Lossless raw codestream written by `j2k_own::encoder`; `threads` is the code-block thread count.
pub(crate) fn encode(image: &Image, resolutions: u8, codeblock: u8, threads: usize) -> Result<Vec<u8>> {
    encode_quality(image, resolutions, codeblock, threads, None)
}

/// Lossless codestream with the given code-block style bits and tile size (see `Encode::Jpeg2000With`).
pub(crate) fn encode_with_options(
    image: &Image,
    resolutions: u8,
    codeblock: u8,
    style: u8,
    tile: u32,
    layers: u8,
    order: u8,
    threads: usize,
) -> Result<Vec<u8>> {
    const SUPPORTED: u8 = t1::STYLE_BYPASS
        | t1::STYLE_RESET
        | t1::STYLE_TERMINATE_ALL
        | t1::STYLE_PREDICTABLE
        | t1::STYLE_CAUSAL
        | t1::STYLE_SEGMENTATION;
    if style & !SUPPORTED != 0 {
        return Err(Error::unsupported("jpeg2000", format!("code-block style {style:#04x}")));
    }
    encode_profile(
        image,
        resolutions,
        codeblock,
        threads,
        None,
        Profile {
            style,
            tile,
            layers: u32::from(layers),
            order,
            ..Profile::default()
        },
    )
}

/// Error a coefficient may bring into the picture at quality 100, in 8-bit sample units: about that of rounding to whole samples.
const FINEST_STEP: f32 = 1.0;
/// The start of the search for a size: finer, so that a large size is not left unused.
const STEP_FOR_SIZE: f32 = 0.5;

/// `step` in 8-bit sample units for samples of `bits`.
fn scale_step(step: f32, bits: u8) -> f32 {
    step * 2f32.powi(i32::from(bits) - 8)
}

/// Quantisation step for `quality` 0 to 100: [`FINEST_STEP`] at 100, doubling every 15 points.
fn step_for_quality(quality: u8, bits: u8) -> f32 {
    scale_step(FINEST_STEP * 2f32.powf(f32::from(100 - quality.min(100)) / 15.0), bits)
}

/// Lossless when `quality` is `None`, otherwise the irreversible 9/7 codestream.
pub(crate) fn encode_quality(
    image: &Image,
    resolutions: u8,
    codeblock: u8,
    threads: usize,
    quality: Option<u8>,
) -> Result<Vec<u8>> {
    encode_profile(image, resolutions, codeblock, threads, quality, Profile::default())
}

/// The irreversible codestream of at most `max_bytes` with the smallest squared error: a fine quantisation, and of every block the coding passes that pay off most.
pub(crate) fn encode_size(
    image: &Image,
    resolutions: u8,
    codeblock: u8,
    threads: usize,
    max_bytes: u64,
) -> Result<Vec<u8>> {
    encode_step(
        image,
        resolutions,
        codeblock,
        threads,
        Some(scale_step(STEP_FOR_SIZE, image.bits())),
        Profile {
            max_bytes: Some(max_bytes),
            ..Profile::default()
        },
    )
}

/// [`encode_quality`] with the codestream variant (high-throughput block coding, RPCL order) chosen.
pub(crate) fn encode_profile(
    image: &Image,
    resolutions: u8,
    codeblock: u8,
    threads: usize,
    quality: Option<u8>,
    profile: Profile,
) -> Result<Vec<u8>> {
    let step = quality.map(|q| step_for_quality(q, image.bits()));
    encode_step(image, resolutions, codeblock, threads, step, profile)
}

fn encode_step(
    image: &Image,
    resolutions: u8,
    codeblock: u8,
    threads: usize,
    step: Option<f32>,
    profile: Profile,
) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if !codeblock.is_power_of_two() || !(4..=64).contains(&codeblock) {
        return Err(Error::InvalidArgument(
            "JPEG 2000 code-block size must be 4, 8, 16, 32 or 64".into(),
        ));
    }
    let cb_exp = codeblock.trailing_zeros() as usize;
    let levels = (u32::from(resolutions.max(1)).min(w.min(h).ilog2() + 1) - 1) as usize;
    super::j2k_own::encoder::encode_with(
        &image.planes(),
        w,
        h,
        image.bits(),
        levels,
        cb_exp,
        threads,
        step,
        profile,
    )
}

/// Fuzz entry: the own encoder's stream must decode losslessly with the own decoder and must not depend on `threads`.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn fuzz_own_roundtrip(data: &[u8]) {
    let [w, h, color, levels, block, rest @ ..] = data else {
        return;
    };
    let (w, h) = (u32::from(*w % 80) + 1, u32::from(*h % 80) + 1);
    let color = [ColorType::Gray, ColorType::Rgb][usize::from(*color % 2)];
    if rest.is_empty() {
        return;
    }
    let samples: Vec<u8> = (0..w as usize * h as usize * color.channels())
        .map(|i| rest[i % rest.len()])
        .collect();
    let Ok(image) = Image::from_u8(w, h, color, samples) else {
        return;
    };
    let (levels, block) = (*levels % 6 + 1, 4_u8 << (*block % 5));
    let (Ok(one), Ok(three)) = (encode(&image, levels, block, 1), encode(&image, levels, block, 3)) else {
        return;
    };
    assert_eq!(one, three, "{w}x{h} {color:?} levels {levels} block {block}");
    let options = super::DecodeOptions {
        scale: crate::Scale::Full,
        limits: crate::Limits::default(),
        threads: 1,
        partial: false,
        ..Default::default()
    };
    let decoded = super::j2k_own::decoder::decode(&one, &options).expect("own stream must decode");
    assert!(decoded == image, "{w}x{h} {color:?} levels {levels} block {block}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_encoder_streams_decode_with_openjp2() {
        for (w, h, color, bits) in [
            (37u32, 21u32, ColorType::Gray, 8u8),
            (64, 48, ColorType::Rgb, 8),
            (50, 33, ColorType::Rgb, 12),
        ] {
            let max = (1u32 << bits) - 1;
            let samples: Vec<u16> = (0..w * h * color.channels() as u32)
                .map(|i| ((i * 31 + (i / w) * 7) % (max + 1)) as u16)
                .collect();
            let planes: Vec<Vec<u16>> = (0..color.channels())
                .map(|k| samples.iter().skip(k).step_by(color.channels()).copied().collect())
                .collect();
            let image = Image::from_planes(w, h, bits, color, &planes).unwrap();
            let stream = encode(&image, 4, 32, 2).unwrap();
            let options = super::super::DecodeOptions {
                scale: crate::Scale::Full,
                limits: crate::Limits::default(),
                threads: 0,
                partial: false,
                ..Default::default()
            };
            assert_eq!(
                decode(&stream, &options).unwrap(),
                image,
                "{w}x{h} {color:?} {bits} bits"
            );
        }
    }
}
