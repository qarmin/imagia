//! Lossless hierarchical JPEG (SOF3 or SOF11 frames refined by SOF7 or SOF15 differential frames).

use super::dec::{Component, Frame, corrupt, decode_components, replicate, unsupported};
use crate::{
    Result,
    codecs::jpeg_hierarchy::{self, Plane},
};

pub(super) fn decode(data: &[u8]) -> Result<Frame> {
    let (dhp, frames) = jpeg_hierarchy::split(data)?;
    let mut references: Vec<Option<Plane>> = vec![None; dhp.comps.len()];
    for frame in &frames {
        if !frame.lossless() {
            return Err(unsupported("DCT frames in a lossless hierarchical file"));
        }
        let c = decode_components(&frame.stream, true)?;
        if c.precision != dhp.precision {
            return Err(corrupt("frame precision differs from DHP"));
        }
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
            references[index] = Some(if frame.differential() {
                let reference = references[index]
                    .as_ref()
                    .ok_or_else(|| corrupt("differential frame without a reference"))?;
                jpeg_hierarchy::reconstruct(&jpeg_hierarchy::expand(reference, frame.expand), &plane, true)?
            } else {
                plane
            });
        }
    }
    let max = i32::from(crate::max_value(dhp.precision));
    let (width, height) = (dhp.width as u32, dhp.height as u32);
    let mut planes = Vec::with_capacity(dhp.comps.len());
    for (d, reference) in dhp.comps.iter().zip(references) {
        let reference = reference.ok_or_else(|| corrupt("DHP component without a frame"))?;
        if (reference.width, reference.height) != dhp.component_size(d) {
            return Err(corrupt("last frame of a component is not the DHP size"));
        }
        if reference.samples.iter().any(|&v| v > max) {
            return Err(corrupt("sample above the frame precision"));
        }
        let samples: Vec<u16> = reference.samples.iter().map(|&v| v as u16).collect();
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
