//! Hierarchical DCT JPEG (T.81 annex J): a non-differential frame refined by differential DCT frames (SOF5, SOF6, SOF13,
//! SOF14) and optionally a final differential lossless frame (SOF7, SOF15, needs the `jpeg-lossless` feature).

use super::wide;
use crate::{
    Error, Image, Limits, Result,
    codecs::jpeg_hierarchy::{self, Plane},
    prelude::*,
};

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

/// The frame's components applied to `references`; the references stay untouched when it fails.
fn apply_frame(
    dhp: &jpeg_hierarchy::Dhp,
    frame: &jpeg_hierarchy::HierFrame,
    references: &mut [Option<Plane>],
    limits: &Limits,
) -> Result<()> {
    let (precision, comps) = frame_planes(frame, limits)?;
    if precision != u32::from(dhp.precision) {
        return Err(corrupt("frame precision differs from DHP"));
    }
    let mut updates = Vec::with_capacity(comps.len());
    for (id, plane) in comps {
        let index = dhp
            .comps
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| corrupt("frame component not in DHP"))?;
        updates.push((
            index,
            if frame.differential() {
                let reference = references[index]
                    .as_ref()
                    .ok_or_else(|| corrupt("differential frame without a reference"))?;
                let expanded = jpeg_hierarchy::expand(reference, frame.expand);
                jpeg_hierarchy::reconstruct(&expanded, &plane, frame.lossless())?
            } else {
                plane
            },
        ));
    }
    for (index, plane) in updates {
        references[index] = Some(plane);
    }
    Ok(())
}

/// With `partial` a frame that fails to decode ends the refinement and the last reference is stretched to the size.
pub(super) fn decode(data: &[u8], limits: &Limits, partial: bool) -> Result<Image> {
    let (dhp, frames) = jpeg_hierarchy::split(data)?;
    limits.check(dhp.width as u32, dhp.height as u32, dhp.comps.len(), 2)?;
    let mut references: Vec<Option<Plane>> = vec![None; dhp.comps.len()];
    for frame in &frames {
        let applied = apply_frame(&dhp, frame, &mut references, limits);
        match applied {
            Err(_) if partial && references.iter().all(Option::is_some) => break,
            other => other?,
        }
    }
    let mut finals = Vec::with_capacity(dhp.comps.len());
    for (d, reference) in dhp.comps.iter().zip(references) {
        let mut reference = reference.ok_or_else(|| corrupt("DHP component without a frame"))?;
        let (width, height) = dhp.component_size(d);
        if (reference.width, reference.height) != (width, height) {
            if !partial {
                return Err(corrupt("last frame of a component is not the DHP size"));
            }
            reference = reference.stretched_to(width, height);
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
