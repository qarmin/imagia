//! HTJ2K (JPEG 2000 Part 15) through htj2k, a safe-Rust port of OpenJPH whose codestreams are byte-identical
//! to OpenJPH's (checked by imgalifier-bench). Lossless: reversible 5/3, 64x64 blocks, RCT for RGB.

use htj2k::codestream::{Codestream, Encoder};
use htj2k::types::Point;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "htj2k";

fn err(e: htj2k::Error) -> Error {
    Error::corrupt(CODEC, e)
}

/// Lossless when `quality` is `None`, otherwise irreversible with the quantisation step of `j2k::step_for_quality`.
pub(crate) fn encode(image: &Image, decompositions: u8, rpcl: bool, quality: Option<u8>) -> Result<Vec<u8>> {
    let comps = image.channels();
    let width = image.width() as usize;
    let mut enc = Encoder::new();
    let siz = enc.access_siz_mut().map_err(err)?;
    siz.set_image_extent(Point::new(image.width(), image.height()));
    siz.set_num_components(comps as u32);
    for c in 0..comps as u32 {
        siz.set_component(c, Point::new(1, 1), u32::from(image.bits()), false)
            .map_err(err)?;
    }
    let cod = enc.access_cod_mut().map_err(err)?;
    cod.set_reversible(quality.is_none());
    cod.set_color_transform(comps >= 3);
    cod.set_block_dims(64, 64).map_err(err)?;
    cod.set_num_decomposition(u32::from(decompositions).min(image.width().min(image.height()).ilog2()))
        .map_err(err)?;
    cod.set_progression_order(if rpcl { "RPCL" } else { "LRCP" })
        .map_err(err)?;
    if let Some(quality) = quality {
        // OpenJPH's step is relative to the sample range: 0.5 sample units at quality 100, doubling every 15 points
        let step = 0.5 * 2f32.powf(f32::from(100 - quality.min(100)) / 15.0) / 256.0;
        enc.access_qcd_mut().map_err(err)?.set_irrev_quant(step);
    }
    enc.set_planar(false).map_err(err)?;
    enc.set_version_comment(None).map_err(err)?;
    let samples = image.samples_u16();
    let mut out = Vec::with_capacity(image.native_len() / 2);
    enc.write_headers(&mut out, &[]).map_err(err)?;
    let mut rows = vec![0_usize; comps];
    while let Some((comp, line)) = enc.exchange().map_err(err)? {
        let c = comp as usize;
        let start = rows[c] * width * comps + c;
        for (x, d) in line.iter_mut().enumerate().take(width) {
            *d = i32::from(samples[start + x * comps]);
        }
        rows[c] += 1;
    }
    enc.flush(&mut out).map_err(err)?;
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut cs = Codestream::new();
    cs.set_memory_limit(options.limits.max_bytes.saturating_mul(4));
    cs.read_headers(bytes).map_err(err)?;
    let siz = cs.access_siz();
    let comps = siz.get_num_components() as usize;
    let extent = siz.get_image_extent();
    let offset = siz.get_image_offset();
    let (w, h) = (extent.x - offset.x, extent.y - offset.y);
    let bits = siz.get_bit_depth(0);
    if !(1..=16).contains(&bits) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit samples")));
    }
    let signed = siz.is_signed(0);
    if (1..comps as u32).any(|c| siz.is_signed(c) != signed || siz.get_bit_depth(c) != bits) {
        return Err(Error::unsupported(
            CODEC,
            "components of different depths or signedness",
        ));
    }
    // Signed samples are shifted into the unsigned range, as the JPEG 2000 decoder does.
    let shift = if signed { 1_i32 << (bits - 1) } else { 0 };
    let color = match comps {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        n => return Err(Error::unsupported(CODEC, format!("{n} components"))),
    };
    options.limits.check(w, h, comps, if bits <= 8 { 1 } else { 2 })?;
    cs.create().map_err(err)?;
    let width = w as usize;
    let max = i32::from(crate::max_value(bits as u8));
    let mut samples = vec![0_u16; width * h as usize * comps];
    let mut rows = vec![0_usize; comps];
    while let Some((comp, line)) = cs.pull().map_err(err)? {
        let c = comp as usize;
        if c >= comps || rows[c] >= h as usize {
            return Err(Error::corrupt(CODEC, "unexpected line"));
        }
        let start = rows[c] * width * comps + c;
        for (x, &v) in line.i32().iter().take(width).enumerate() {
            samples[start + x * comps] = (v + shift).clamp(0, max) as u16;
        }
        rows[c] += 1;
    }
    Image::from_samples(w, h, bits as u8, color, samples)
}
