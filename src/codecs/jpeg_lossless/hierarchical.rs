//! Lossless hierarchical JPEG (SOF3 or SOF11 frames refined by SOF7 or SOF15 differential frames).

use super::dec::{Component, Frame, corrupt, decode_components, replicate, unsupported};
use crate::{
    Result,
    codecs::jpeg_hierarchy::{self, Plane},
    prelude::*,
};

/// The frame's components applied to `references`; the references stay untouched when it fails.
fn apply_frame(
    dhp: &jpeg_hierarchy::Dhp,
    frame: &jpeg_hierarchy::HierFrame,
    references: &mut [Option<Plane>],
) -> Result<()> {
    if !frame.lossless() {
        return Err(unsupported("DCT frames in a lossless hierarchical file"));
    }
    let c = decode_components(&frame.stream, true, false)?;
    if c.precision != dhp.precision {
        return Err(corrupt("frame precision differs from DHP"));
    }
    let mut updates = Vec::with_capacity(c.comps.len());
    for (comp, samples) in c.comps.iter().zip(&c.planes) {
        let index = dhp
            .comps
            .iter()
            .position(|d| d.id == comp.id)
            .ok_or_else(|| corrupt("frame component not in DHP"))?;
        let (width, height) = c.size_of(comp);
        let plane = Plane {
            width,
            height,
            samples: samples.iter().map(|&v| i32::from(v)).collect(),
        };
        updates.push((
            index,
            if frame.differential() {
                let reference = references[index]
                    .as_ref()
                    .ok_or_else(|| corrupt("differential frame without a reference"))?;
                jpeg_hierarchy::reconstruct(&jpeg_hierarchy::expand(reference, frame.expand), &plane, true)?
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
pub(super) fn decode(data: &[u8], partial: bool) -> Result<Frame> {
    let (dhp, frames) = jpeg_hierarchy::split(data)?;
    let mut references: Vec<Option<Plane>> = vec![None; dhp.comps.len()];
    for frame in &frames {
        match apply_frame(&dhp, frame, &mut references) {
            Err(_) if partial && references.iter().all(Option::is_some) => break,
            other => other?,
        }
    }
    let max = i32::from(crate::max_value(dhp.precision));
    let (width, height) = (dhp.width as u32, dhp.height as u32);
    let mut planes = Vec::with_capacity(dhp.comps.len());
    for (d, reference) in dhp.comps.iter().zip(references) {
        let mut reference = reference.ok_or_else(|| corrupt("DHP component without a frame"))?;
        let (cw, ch) = dhp.component_size(d);
        if (reference.width, reference.height) != (cw, ch) {
            if !partial {
                return Err(corrupt("last frame of a component is not the DHP size"));
            }
            reference = reference.stretched_to(cw, ch);
        }
        if !partial && reference.samples.iter().any(|&v| v > max) {
            return Err(corrupt("sample above the frame precision"));
        }
        let samples: Vec<u16> = reference.samples.iter().map(|&v| v.min(max) as u16).collect();
        let comp = Component {
            id: d.id,
            h: d.h,
            v: d.v,
        };
        planes.push(replicate(&samples, width, height, &comp, dhp.max_factors()));
    }
    Ok(Frame {
        width,
        height,
        precision: dhp.precision,
        planes,
    })
}
