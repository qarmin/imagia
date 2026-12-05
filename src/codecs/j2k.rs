//! JPEG 2000 through openjp2 (pure-Rust port of OpenJPEG; its codestreams equal OpenJPEG 2.5's apart from
//! the COM marker). Encodes lossless (reversible 5/3, one layer, MCT for RGB) raw codestreams as DICOM stores
//! them; decodes codestreams and JP2 files, lossy ones too.

use openjp2::{ColorSpace, CoreImage, CoreImageComp, DecodeParameters, EncodeParameters, Image as J2kImage};

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jpeg2000";

pub(crate) fn encode(image: &Image, resolutions: u8, codeblock: u8) -> Result<Vec<u8>> {
    let (w, h, prec) = (image.width(), image.height(), u32::from(image.bits()));
    let mut core = CoreImage::new();
    core.x1 = w;
    core.y1 = h;
    core.numcomps = image.channels() as u32;
    core.color_space = if image.color().is_gray() {
        ColorSpace::Gray
    } else {
        ColorSpace::Srgb
    };
    core.comps = image
        .planes()
        .into_iter()
        .map(|plane| CoreImageComp {
            dx: 1,
            dy: 1,
            w,
            h,
            x0: 0,
            y0: 0,
            prec,
            bpp: prec,
            sgnd: 0,
            resno_decoded: 0,
            factor: 0,
            alpha: 0,
            data: plane.into_iter().map(i32::from).collect(),
        })
        .collect();
    // A small image cannot take every decomposition: at most log2(shorter side) of them.
    let resolutions = u32::from(resolutions.max(1)).min(w.min(h).ilog2() + 1);
    let mut params = EncodeParameters::new()
        .num_resolutions(resolutions)
        .irreversible(false)
        .num_layers(1)
        .codeblock_width(u32::from(codeblock))
        .codeblock_height(u32::from(codeblock));
    params.low_level().tcp_mct = i8::from(image.channels() >= 3);
    J2kImage::from_core_image(core)
        .encode(params)
        .map_err(|e| Error::unsupported(CODEC, e))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let image =
        J2kImage::from_bytes_with(bytes, DecodeParameters::new().strict(true)).map_err(|e| Error::corrupt(CODEC, e))?;
    let comps = image.components();
    let full = comps
        .iter()
        .find(|c| c.dx == 1 && c.dy == 1)
        .ok_or_else(|| Error::unsupported(CODEC, "no component at full resolution"))?;
    let (w, h) = (full.w, full.h);
    let prec = comps.iter().map(|c| c.prec).max().unwrap_or(0);
    if !(1..=16).contains(&prec) {
        return Err(Error::unsupported(CODEC, format!("{prec}-bit samples")));
    }
    let color = match comps.len() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        n => return Err(Error::unsupported(CODEC, format!("{n} components"))),
    };
    options
        .limits
        .check(w, h, color.channels(), if prec <= 8 { 1 } else { 2 })?;
    let max = i32::from(crate::max_value(prec as u8));
    let planes = comps
        .iter()
        .map(|c| {
            let data = c.data().ok_or_else(|| Error::corrupt(CODEC, "no samples"))?;
            // signed samples are shifted into the unsigned range; subsampled components are repeated
            let shift = if c.sgnd != 0 { 1i32 << (c.prec - 1) } else { 0 };
            let (cw, ch) = (c.w as usize, c.h as usize);
            if data.len() < cw * ch || cw == 0 || ch == 0 {
                return Err(Error::corrupt(CODEC, "short component"));
            }
            let mut plane = Vec::with_capacity(w as usize * h as usize);
            for y in 0..h as usize {
                let row = (y / c.dy as usize).min(ch - 1) * cw;
                for x in 0..w as usize {
                    let v = data[row + (x / c.dx as usize).min(cw - 1)] + shift;
                    plane.push(v.clamp(0, max) as u16);
                }
            }
            Ok(plane)
        })
        .collect::<Result<Vec<Vec<u16>>>>()?;
    Image::from_planes(w, h, prec as u8, color, &planes)
}

#[cfg_attr(not(test), allow(dead_code, reason = "switched in once its streams are checked against openjp2"))]
/// Same stream layout as `encode` but written by `j2k_own::encoder`; `threads` is the code-block thread count.
pub(crate) fn encode_own(image: &Image, resolutions: u8, codeblock: u8, threads: usize) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if !codeblock.is_power_of_two() || !(4..=64).contains(&codeblock) {
        return Err(Error::InvalidArgument("JPEG 2000 code-block size must be 4, 8, 16, 32 or 64".into()));
    }
    let cb_exp = codeblock.trailing_zeros() as usize;
    let levels = (u32::from(resolutions.max(1)).min(w.min(h).ilog2() + 1) - 1) as usize;
    super::j2k_own::encoder::encode(&image.planes(), w, h, image.bits(), levels, cb_exp, threads)
}

/// Fuzz entry: the own encoder's stream must decode losslessly with the own decoder and must not depend on `threads`.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn fuzz_own_roundtrip(data: &[u8]) {
    let [w, h, color, levels, block, rest @ ..] = data else { return };
    let (w, h) = (u32::from(*w % 80) + 1, u32::from(*h % 80) + 1);
    let color = [ColorType::Gray, ColorType::Rgb][usize::from(*color % 2)];
    if rest.is_empty() {
        return;
    }
    let samples: Vec<u8> = (0..w as usize * h as usize * color.channels()).map(|i| rest[i % rest.len()]).collect();
    let Ok(image) = Image::from_u8(w, h, color, samples) else { return };
    let (levels, block) = (*levels % 6 + 1, 4_u8 << (*block % 5));
    let (Ok(one), Ok(three)) = (encode_own(&image, levels, block, 1), encode_own(&image, levels, block, 3)) else {
        return;
    };
    assert_eq!(one, three, "{w}x{h} {color:?} levels {levels} block {block}");
    let options = super::DecodeOptions {
        scale: crate::Scale::Full,
        limits: crate::Limits::default(),
        threads: 1,
        partial: false,
    };
    let decoded = super::j2k_own::decoder::decode(&one, &options).expect("own stream must decode");
    assert!(decoded == image, "{w}x{h} {color:?} levels {levels} block {block}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_encoder_streams_decode_with_openjp2() {
        for (w, h, color, bits) in [(37u32, 21u32, ColorType::Gray, 8u8), (64, 48, ColorType::Rgb, 8), (50, 33, ColorType::Rgb, 12)] {
            let max = (1u32 << bits) - 1;
            let samples: Vec<u16> = (0..w * h * color.channels() as u32)
                .map(|i| ((i * 31 + (i / w) * 7) % (max + 1)) as u16)
                .collect();
            let planes: Vec<Vec<u16>> = (0..color.channels())
                .map(|k| samples.iter().skip(k).step_by(color.channels()).copied().collect())
                .collect();
            let image = Image::from_planes(w, h, bits, color, &planes).unwrap();
            let stream = encode_own(&image, 4, 32, 2).unwrap();
            let options = super::super::DecodeOptions {
                scale: crate::Scale::Full,
                limits: crate::Limits::default(),
                threads: 0,
                partial: false,
            };
            assert_eq!(decode(&stream, &options).unwrap(), image, "{w}x{h} {color:?} {bits} bits");
        }
    }
}
