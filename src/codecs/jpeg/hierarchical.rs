//! Hierarchical DCT JPEG (T.81 annex J): a non-differential frame refined by differential DCT frames (SOF5, SOF6, SOF13,
//! SOF14) and optionally a final differential lossless frame (SOF7, SOF15, needs the `jpeg-lossless` feature).

use super::wide;
use crate::codecs::jpeg_hierarchy::{self, Plane};
use crate::{Error, Image, Limits, Result};

fn corrupt(m: &str) -> Error {
    Error::corrupt("jpeg", m)
}

/// Components of one frame: id and plane.
fn frame_planes(frame: &jpeg_hierarchy::HierFrame, limits: &Limits) -> Result<(u32, Vec<(u8, Plane)>)> {
    if frame.lossless() {
        #[cfg(feature = "jpeg-lossless")]
        {
            let (precision, comps) = crate::codecs::jpeg_lossless::hierarchical_frame(&frame.stream)?;
            return Ok((u32::from(precision), comps));
        }
        #[cfg(not(feature = "jpeg-lossless"))]
        return Err(Error::unsupported(
            "jpeg",
            "lossless hierarchical frames need the jpeg-lossless feature",
        ));
    }
    let (precision, comps) = wide::frame_components(&frame.stream, limits)?;
    Ok((precision, comps.into_iter().map(|(id, _, _, p)| (id, p)).collect()))
}

pub(super) fn decode(data: &[u8], limits: &Limits) -> Result<Image> {
    let (dhp, frames) = jpeg_hierarchy::split(data)?;
    limits.check(dhp.width as u32, dhp.height as u32, dhp.comps.len(), 2)?;
    let mut references: Vec<Option<Plane>> = vec![None; dhp.comps.len()];
    for frame in &frames {
        let (precision, comps) = frame_planes(frame, limits)?;
        if precision != u32::from(dhp.precision) {
            return Err(corrupt("frame precision differs from DHP"));
        }
        for (id, plane) in comps {
            let index = dhp
                .comps
                .iter()
                .position(|d| d.id == id)
                .ok_or_else(|| corrupt("frame component not in DHP"))?;
            references[index] = Some(if frame.differential() {
                let reference = references[index]
                    .as_ref()
                    .ok_or_else(|| corrupt("differential frame without a reference"))?;
                let expanded = jpeg_hierarchy::expand(reference, frame.expand);
                jpeg_hierarchy::reconstruct(&expanded, &plane, frame.lossless())?
            } else {
                plane
            });
        }
    }
    let mut finals = Vec::with_capacity(dhp.comps.len());
    for (d, reference) in dhp.comps.iter().zip(references) {
        let reference = reference.ok_or_else(|| corrupt("DHP component without a frame"))?;
        if (reference.width, reference.height) != dhp.component_size(d) {
            return Err(corrupt("last frame of a component is not the DHP size"));
        }
        finals.push((d.id, d.h, d.v, reference));
    }
    wide::hierarchical_image(
        (dhp.width, dhp.height),
        u32::from(dhp.precision),
        &finals,
        dhp.adobe_transform,
    )
}
