//! Frame sequence composition: blends each decoded frame onto the canvas, keeps the reference slots and yields the visible canvases.

use super::{
    blend::{FrameBlend, ReferenceStore, blend_frame},
    frame::{BlendMode, FrameHeader, FrameType},
    headers::ImageHeader,
    vardct::hf_dequant::SamplePlane,
};
use crate::{Result, prelude::*};

/// A decoded frame at its own size: colour channels then extra channels.
pub(crate) struct RenderedFrame {
    /// Samples as displayed (after the colour transform).
    pub display: Vec<SamplePlane>,
    /// Samples before the colour transform, only needed when the frame is saved with `save_before_ct`.
    pub before_ct: Option<Vec<SamplePlane>>,
}

pub(crate) struct Compositor {
    store: ReferenceStore,
    image_width: usize,
    image_height: usize,
    color_channels: usize,
    alpha_premultiplied: Vec<bool>,
}

impl Compositor {
    pub(crate) fn new(image: &ImageHeader) -> Self {
        Self {
            store: ReferenceStore::default(),
            image_width: image.size.width as usize,
            image_height: image.size.height as usize,
            color_channels: if image.metadata.xyb_encoded {
                3
            } else {
                image.colour_channels()
            },
            alpha_premultiplied: image
                .metadata
                .extra_channels
                .iter()
                .map(|e| e.alpha_associated)
                .collect(),
        }
    }

    pub(crate) fn store(&self) -> &ReferenceStore {
        &self.store
    }

    fn blend(&self, header: &FrameHeader, planes: &[SamplePlane]) -> Result<Vec<SamplePlane>> {
        let params = FrameBlend {
            x0: header.x0,
            y0: header.y0,
            image_width: self.image_width,
            image_height: self.image_height,
            color_channels: self.color_channels,
            color: header.blending,
            extra: &header.ec_blending,
            alpha_premultiplied: &self.alpha_premultiplied,
        };
        blend_frame(planes, &params, &self.store)
    }

    /// Whether the frame covers the whole canvas and overwrites every channel, so the canvas is the frame itself.
    fn replaces_canvas(&self, header: &FrameHeader, planes: &[SamplePlane]) -> bool {
        let covers = |plane: &SamplePlane| plane.width == self.image_width && plane.height == self.image_height;
        header.x0 == 0
            && header.y0 == 0
            && planes.len() == self.color_channels + header.ec_blending.len()
            && planes.iter().all(covers)
            && matches!(header.blending.mode, BlendMode::Replace)
            && header.ec_blending.iter().all(|b| matches!(b.mode, BlendMode::Replace))
    }

    /// Adds one frame; returns the canvas when the frame is visible (regular or skip-progressive). LF frames only feed the next frame and are ignored here.
    pub(crate) fn push(&mut self, header: &FrameHeader, frame: RenderedFrame) -> Result<Option<Vec<SamplePlane>>> {
        if header.frame_type == FrameType::LfFrame {
            return Ok(None);
        }
        let RenderedFrame { display, before_ct } = frame;
        if header.frame_type == FrameType::ReferenceOnly {
            // keeps its own size, which may be larger than the canvas
            self.store
                .save(header.save_as_reference, before_ct.unwrap_or(display))?;
            return Ok(None);
        }
        let canvas = if self.replaces_canvas(header, &display) {
            display
        } else {
            self.blend(header, &display)?
        };
        let frame = RenderedFrame {
            display: Vec::new(),
            before_ct,
        };
        let saved = !header.is_last && (header.duration == 0 || header.save_as_reference != 0);
        if saved {
            let slot = match (&frame.before_ct, header.save_before_ct) {
                (Some(before), true) => self.blend(header, before)?,
                _ => canvas.clone(),
            };
            self.store.save(header.save_as_reference, slot)?;
        }
        Ok(header.frame_type.is_normal().then_some(canvas))
    }
}
