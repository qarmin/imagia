//! Frame blending onto the image canvas and the four reference frame slots (ISO 18181-1 frame header blending info). Reuses the per sample blend of patches.

use super::{
    frame::{BlendMode, BlendingInfo},
    patches::{PatchBlendMode, PixelBlend, blend_pixel},
    vardct::hf_dequant::SamplePlane,
};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";

fn corrupt(what: &'static str) -> Error {
    Error::corrupt(CODEC, what)
}

fn patch_mode(mode: BlendMode) -> PatchBlendMode {
    match mode {
        BlendMode::Replace => PatchBlendMode::Replace,
        BlendMode::Add => PatchBlendMode::Add,
        BlendMode::Blend => PatchBlendMode::BlendAbove,
        BlendMode::MulAdd => PatchBlendMode::MulAddAbove,
        BlendMode::Mul => PatchBlendMode::Mul,
    }
}

/// The four reference frame slots; each holds the colour channels then the extra channels at image size.
#[derive(Default)]
pub(crate) struct ReferenceStore {
    slots: [Option<Vec<SamplePlane>>; 4],
}

impl ReferenceStore {
    pub(crate) fn save(&mut self, slot: u32, planes: Vec<SamplePlane>) -> Result<()> {
        *self
            .slots
            .get_mut(slot as usize)
            .ok_or_else(|| corrupt("reference slot"))? = Some(planes);
        Ok(())
    }

    pub(crate) fn get(&self, slot: u32) -> Option<&[SamplePlane]> {
        self.slots.get(slot as usize).and_then(|s| s.as_deref())
    }
}

/// Where a frame goes and how its channels combine with the references.
pub(crate) struct FrameBlend<'a> {
    pub x0: i32,
    pub y0: i32,
    pub image_width: usize,
    pub image_height: usize,
    pub color_channels: usize,
    pub color: BlendingInfo,
    pub extra: &'a [BlendingInfo],
    /// Per extra channel, whether it is premultiplied alpha.
    pub alpha_premultiplied: &'a [bool],
}

/// Places `frame` (colour channels then extra channels at the frame's own size) onto an image sized canvas that starts as the reference named by each channel's blending source (zeros when that slot is empty).
pub(crate) fn blend_frame(
    frame: &[SamplePlane],
    params: &FrameBlend,
    store: &ReferenceStore,
) -> Result<Vec<SamplePlane>> {
    if frame.len() != params.color_channels + params.extra.len() {
        return Err(corrupt("blend channel count"));
    }
    let (iw, ih) = (params.image_width, params.image_height);
    let mut out = Vec::with_capacity(frame.len());
    for (idx, new) in frame.iter().enumerate() {
        let info = if idx < params.color_channels {
            params.color
        } else {
            params.extra[idx - params.color_channels]
        };
        if matches!(info.mode, BlendMode::Replace)
            && params.x0 == 0
            && params.y0 == 0
            && new.width == iw
            && new.height == ih
        {
            out.push(SamplePlane {
                width: iw,
                height: ih,
                data: new.data.clone(),
            });
            continue;
        }
        let base = store.get(info.source);
        let mut plane = match base.and_then(|b| b.get(idx)) {
            Some(p) if p.width == iw && p.height == ih => SamplePlane {
                width: iw,
                height: ih,
                data: p.data.clone(),
            },
            Some(_) => return Err(corrupt("reference frame size")),
            None => SamplePlane {
                width: iw,
                height: ih,
                data: vec![0.0; iw * ih],
            },
        };
        let mode = patch_mode(info.mode);
        let alpha_idx = mode
            .uses_alpha()
            .then(|| info.alpha_channel as usize + params.color_channels);
        if alpha_idx.is_some_and(|a| a >= frame.len()) {
            return Err(corrupt("blend alpha channel"));
        }
        let pixel = PixelBlend {
            mode,
            clamp: info.clamp,
            is_alpha_channel: alpha_idx == Some(idx),
            premultiplied: alpha_idx
                .and_then(|a| params.alpha_premultiplied.get(a - params.color_channels).copied())
                .unwrap_or(false),
        };
        let base_alpha: Option<&SamplePlane> = alpha_idx.and_then(|a| base.and_then(|b| b.get(a)));
        let new_alpha = alpha_idx.map(|a| &frame[a]);
        for fy in 0..new.height {
            let y = params.y0 as i64 + fy as i64;
            if y < 0 || y >= ih as i64 {
                continue;
            }
            for fx in 0..new.width {
                let x = params.x0 as i64 + fx as i64;
                if x < 0 || x >= iw as i64 {
                    continue;
                }
                let dst = y as usize * iw + x as usize;
                let src = fy * new.width + fx;
                let ba = base_alpha.and_then(|a| a.data.get(dst).copied()).unwrap_or(0.0);
                let na = new_alpha.and_then(|a| a.data.get(src).copied()).unwrap_or(0.0);
                plane.data[dst] = blend_pixel(&pixel, plane.data[dst], new.data[src], ba, na);
            }
        }
        out.push(plane);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(w: usize, h: usize, v: f32) -> SamplePlane {
        SamplePlane {
            width: w,
            height: h,
            data: vec![v; w * h],
        }
    }

    fn info(mode: BlendMode, source: u32) -> BlendingInfo {
        BlendingInfo {
            mode,
            alpha_channel: 0,
            clamp: false,
            source,
        }
    }

    fn params(x0: i32, y0: i32, color: BlendingInfo) -> FrameBlend<'static> {
        FrameBlend {
            x0,
            y0,
            image_width: 4,
            image_height: 4,
            color_channels: 1,
            color,
            extra: &[],
            alpha_premultiplied: &[],
        }
    }

    #[test]
    fn replace_without_reference_places_on_zeros() {
        let store = ReferenceStore::default();
        let out = blend_frame(&[plane(2, 2, 1.0)], &params(1, 1, info(BlendMode::Replace, 0)), &store).unwrap();
        assert_eq!(out[0].data[0], 0.0);
        assert_eq!(out[0].data[5], 1.0);
        assert_eq!(out[0].data[10], 1.0);
        assert_eq!(out[0].data[15], 0.0);
    }

    #[test]
    fn add_uses_the_reference_slot() {
        let mut store = ReferenceStore::default();
        store.save(2, vec![plane(4, 4, 0.5)]).unwrap();
        let out = blend_frame(&[plane(4, 4, 0.25)], &params(0, 0, info(BlendMode::Add, 2)), &store).unwrap();
        assert!(out[0].data.iter().all(|&v| (v - 0.75).abs() < 1e-6));
    }

    #[test]
    fn frame_outside_the_canvas_is_clipped() {
        let store = ReferenceStore::default();
        let out = blend_frame(&[plane(3, 3, 1.0)], &params(-2, 3, info(BlendMode::Replace, 0)), &store).unwrap();
        assert_eq!(out[0].data.iter().filter(|&&v| (v - 1.0).abs() < 1e-6).count(), 1);
        assert_eq!(out[0].data[12], 1.0);
    }

    #[test]
    fn wrong_reference_size_is_an_error() {
        let mut store = ReferenceStore::default();
        store.save(0, vec![plane(2, 2, 0.0)]).unwrap();
        assert!(blend_frame(&[plane(1, 1, 1.0)], &params(0, 0, info(BlendMode::Replace, 0)), &store).is_err());
    }

    #[test]
    fn bad_slot_is_an_error() {
        assert!(ReferenceStore::default().save(4, vec![]).is_err());
    }
}
