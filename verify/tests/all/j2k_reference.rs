//! openjp2 as the reference of the own JPEG 2000 codec (the library itself no longer links it).
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Image};
use openjp2::{ColorSpace, CoreImage, CoreImageComp, DecodeParameters, EncodeParameters, Image as J2kImage};

type Result<T> = std::result::Result<T, String>;

pub fn encode(image: &Image, resolutions: u8, codeblock: u8) -> Result<Vec<u8>> {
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
        .map_err(|e| ToString::to_string(&e))
}

pub fn decode(bytes: &[u8]) -> Result<Image> {
    let image =
        J2kImage::from_bytes_with(bytes, DecodeParameters::new().strict(true)).map_err(|e| ToString::to_string(&e))?;
    let comps = image.components();
    if comps.iter().any(|c| c.dx != 1 || c.dy != 1) {
        // opj_decompress converts subsampled sYCC to RGB in the application, not in openjp2; tests/all/j2k_subsampled
        // compares our output with the tool's
        return Err(ToString::to_string(&"subsampled components"));
    }
    let full = comps
        .iter()
        .find(|c| c.dx == 1 && c.dy == 1)
        .ok_or_else(|| ToString::to_string(&"no component at full resolution"))?;
    let (w, h) = (full.w, full.h);
    let prec = comps.iter().map(|c| c.prec).max().unwrap_or(0);
    if !(1..=16).contains(&prec) {
        return Err(ToString::to_string(&format!("{prec}-bit samples")));
    }
    let color = match comps.len() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        n => return Err(ToString::to_string(&format!("{n} components"))),
    };
    let max = (1i32 << prec) - 1;
    let planes = comps
        .iter()
        .map(|c| {
            let data = c.data().ok_or_else(|| ToString::to_string(&"no samples"))?;
            // signed samples are shifted into the unsigned range; subsampled components are repeated
            let shift = if c.sgnd != 0 { 1i32 << (c.prec - 1) } else { 0 };
            let (cw, ch) = (c.w as usize, c.h as usize);
            if data.len() < cw * ch || cw == 0 || ch == 0 {
                return Err(ToString::to_string(&"short component"));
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
    Image::from_planes(w, h, prec as u8, color, &planes).map_err(|e| e.to_string())
}
