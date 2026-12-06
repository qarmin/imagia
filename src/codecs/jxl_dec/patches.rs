//! Patches of a frame (ISO 18181-1 section on patches): the parsed patch list and the blending of reference frame regions into the frame. Ported from `jxl-frame` 0.13 `data/patch.rs` and `jxl-render` 0.12.4 `blend.rs` (MIT/Apache).

use super::bitreader::{BitReader, unpack_signed};
use super::entropy::Decoder;
use super::vardct::hf_dequant::SamplePlane;
use crate::{Error, Result};

const CODEC: &str = "jxl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatchBlendMode {
    None,
    Replace,
    Add,
    Mul,
    BlendAbove,
    BlendBelow,
    MulAddAbove,
    MulAddBelow,
}

impl PatchBlendMode {
    fn from_u32(v: u32) -> Result<Self> {
        Ok(match v {
            0 => Self::None,
            1 => Self::Replace,
            2 => Self::Add,
            3 => Self::Mul,
            4 => Self::BlendAbove,
            5 => Self::BlendBelow,
            6 => Self::MulAddAbove,
            7 => Self::MulAddBelow,
            _ => return Err(Error::corrupt(CODEC, "patch blend mode")),
        })
    }

    pub(crate) fn uses_alpha(self) -> bool {
        matches!(
            self,
            Self::BlendAbove | Self::BlendBelow | Self::MulAddAbove | Self::MulAddBelow
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PatchBlending {
    pub mode: PatchBlendMode,
    pub alpha_channel: u32,
    pub clamp: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PatchTarget {
    pub x: i32,
    pub y: i32,
    /// One entry for the colour channels, then one per extra channel.
    pub blending: Vec<PatchBlending>,
}

#[derive(Clone, Debug)]
pub(crate) struct PatchRef {
    pub ref_idx: u32,
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub targets: Vec<PatchTarget>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Patches {
    pub refs: Vec<PatchRef>,
}

impl Patches {
    /// `alpha_channels` lists the extra channel indices of alpha channels; the stream is entropy coded with 10 contexts.
    pub(crate) fn parse(
        r: &mut BitReader,
        num_extra: usize,
        alpha_channels: &[u32],
        frame_width: u32,
        frame_height: u32,
    ) -> Result<Self> {
        let mut decoder = Decoder::parse(r, 10)?;
        decoder.begin(r)?;
        let max_refs = (frame_width as u64 * frame_height as u64 / 16).min(1 << 24) as u32;
        let max_patches = max_refs.saturating_mul(4);
        let num_refs = decoder.read(r, 0, 0)?;
        if num_refs > max_refs {
            return Err(Error::corrupt(CODEC, "too many patches"));
        }
        let mut total = 0u32;
        let mut refs = Vec::with_capacity(num_refs.min(1024) as usize);
        for _ in 0..num_refs {
            let ref_idx = decoder.read(r, 1, 0)?;
            if ref_idx >= 4 {
                return Err(Error::corrupt(CODEC, "patch reference index"));
            }
            let x0 = decoder.read(r, 3, 0)?;
            let y0 = decoder.read(r, 3, 0)?;
            let width = decoder.read(r, 2, 0)?.saturating_add(1);
            let height = decoder.read(r, 2, 0)?.saturating_add(1);
            let count = decoder.read(r, 7, 0)?.saturating_add(1);
            total = total.saturating_add(count);
            if total > max_patches {
                return Err(Error::corrupt(CODEC, "too many patches"));
            }
            let mut targets = Vec::with_capacity(count.min(1024) as usize);
            let mut prev: Option<(i32, i32)> = None;
            for _ in 0..count {
                let (x, y) = match prev {
                    Some((px, py)) => {
                        let dx = unpack_signed(decoder.read(r, 6, 0)?);
                        let dy = unpack_signed(decoder.read(r, 6, 0)?);
                        match (px.checked_add(dx), py.checked_add(dy)) {
                            (Some(x), Some(y)) => (x, y),
                            _ => return Err(Error::corrupt(CODEC, "patch coordinate overflow")),
                        }
                    }
                    None => {
                        let x = decoder.read(r, 4, 0)?;
                        let y = decoder.read(r, 4, 0)?;
                        (
                            i32::try_from(x).unwrap_or(i32::MAX),
                            i32::try_from(y).unwrap_or(i32::MAX),
                        )
                    }
                };
                prev = Some((x, y));
                let mut blending = Vec::with_capacity(num_extra + 1);
                for _ in 0..=num_extra {
                    let raw = decoder.read(r, 5, 0)?;
                    let mode = PatchBlendMode::from_u32(raw)?;
                    let alpha_channel = if raw >= 4 && alpha_channels.len() >= 2 {
                        decoder.read(r, 8, 0)?
                    } else {
                        alpha_channels.first().copied().unwrap_or(0)
                    };
                    let clamp = raw >= 3 && decoder.read(r, 9, 0)? != 0;
                    if mode.uses_alpha() && alpha_channel as usize >= num_extra {
                        return Err(Error::corrupt(CODEC, "patch alpha channel"));
                    }
                    blending.push(PatchBlending {
                        mode,
                        alpha_channel,
                        clamp,
                    });
                }
                targets.push(PatchTarget { x, y, blending });
            }
            refs.push(PatchRef {
                ref_idx,
                x0,
                y0,
                width,
                height,
                targets,
            });
        }
        decoder.finalize(r)?;
        Ok(Self { refs })
    }
}

pub(crate) struct PixelBlend {
    pub mode: PatchBlendMode,
    pub clamp: bool,
    /// The channel being blended is the alpha channel named by the blending info.
    pub is_alpha_channel: bool,
    pub premultiplied: bool,
}

/// Blends one sample; `base_alpha` and `new_alpha` are the alpha samples of the same pixel for the alpha using modes.
pub(crate) fn blend_pixel(p: &PixelBlend, base: f32, new: f32, base_alpha: f32, new_alpha: f32) -> f32 {
    match p.mode {
        PatchBlendMode::None => base,
        PatchBlendMode::Replace => new,
        PatchBlendMode::Add => base + new,
        PatchBlendMode::Mul => base * if p.clamp { new.clamp(0.0, 1.0) } else { new },
        PatchBlendMode::BlendAbove | PatchBlendMode::BlendBelow => {
            let swapped = p.mode == PatchBlendMode::BlendBelow;
            if p.is_alpha_channel {
                let (b, mut n) = if swapped { (new, base) } else { (base, new) };
                if p.clamp {
                    n = n.clamp(0.0, 1.0);
                }
                return b + n * (1.0 - b);
            }
            let (bs, ns, ba, mut na) = if swapped {
                (new, base, new_alpha, base_alpha)
            } else {
                (base, new, base_alpha, new_alpha)
            };
            if p.clamp {
                na = na.clamp(0.0, 1.0);
            }
            if p.premultiplied {
                ns + bs * (1.0 - na)
            } else {
                let mixed = 1.0 - (1.0 - na) * (1.0 - ba);
                let recip = if mixed > 0.0 { mixed.recip() } else { 0.0 };
                (na * ns + ba * bs * (1.0 - na)) * recip
            }
        }
        PatchBlendMode::MulAddAbove | PatchBlendMode::MulAddBelow => {
            let swapped = p.mode == PatchBlendMode::MulAddBelow;
            if p.is_alpha_channel {
                return if swapped { new } else { base };
            }
            let (bs, ns, mut na) = if swapped {
                (new, base, base_alpha)
            } else {
                (base, new, new_alpha)
            };
            if p.clamp {
                na = na.clamp(0.0, 1.0);
            }
            bs + na * ns
        }
    }
}

/// Blends the patches of `patch_ref` taken from `reference` into `base`; both hold the colour channels first, then the extra channels, all at the frame size of their own frame. `alpha_premultiplied[i]` tells whether extra channel `i` is premultiplied alpha.
pub(crate) fn apply_patch_ref(
    base: &mut [SamplePlane],
    reference: &[SamplePlane],
    patch_ref: &PatchRef,
    color_channels: usize,
    alpha_premultiplied: &[bool],
) -> Result<()> {
    if base.len() != reference.len() || base.len() < color_channels {
        return Err(Error::corrupt(CODEC, "patch reference channel count"));
    }
    for target in &patch_ref.targets {
        if target.blending.len() + color_channels != base.len() + 1 {
            return Err(Error::corrupt(CODEC, "patch blending count"));
        }
        for idx in 0..base.len() {
            let info = target.blending[idx.saturating_sub(color_channels - 1)];
            if info.mode == PatchBlendMode::None {
                continue;
            }
            let (bw, bh) = (base[idx].width as i64, base[idx].height as i64);
            let (rw, rh) = (reference[idx].width as i64, reference[idx].height as i64);
            let alpha_idx = info
                .mode
                .uses_alpha()
                .then(|| info.alpha_channel as usize + color_channels);
            if alpha_idx.is_some_and(|a| a >= base.len()) {
                return Err(Error::corrupt(CODEC, "patch alpha channel"));
            }
            let params = PixelBlend {
                mode: info.mode,
                clamp: info.clamp,
                is_alpha_channel: alpha_idx == Some(idx),
                premultiplied: alpha_idx
                    .and_then(|a| alpha_premultiplied.get(a - color_channels).copied())
                    .unwrap_or(false),
            };
            let base_alpha: Option<Vec<f32>> = alpha_idx.filter(|&a| a != idx).map(|a| base[a].data.clone());
            let new_alpha = alpha_idx.filter(|&a| a != idx).map(|a| &reference[a]);
            let (tx, ty) = (target.x as i64, target.y as i64);
            let (sx0, sy0) = (patch_ref.x0 as i64, patch_ref.y0 as i64);
            let (pw, ph) = (patch_ref.width as i64, patch_ref.height as i64);
            for dy in 0..ph {
                let (by, sy) = (ty + dy, sy0 + dy);
                if by < 0 || by >= bh || sy >= rh {
                    continue;
                }
                for dx in 0..pw {
                    let (bx, sx) = (tx + dx, sx0 + dx);
                    if bx < 0 || bx >= bw || sx >= rw {
                        continue;
                    }
                    let b_pos = by as usize * bw as usize + bx as usize;
                    let s_pos = sy as usize * rw as usize + sx as usize;
                    let ba = base_alpha.as_ref().map_or(0.0, |a| a[b_pos]);
                    let na = new_alpha.map_or(0.0, |a| a.data.get(s_pos).copied().unwrap_or(0.0));
                    let out = blend_pixel(&params, base[idx].data[b_pos], reference[idx].data[s_pos], ba, na);
                    base[idx].data[b_pos] = out;
                }
            }
        }
    }
    Ok(())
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

    fn one_target(mode: PatchBlendMode, x: i32, y: i32) -> PatchRef {
        let blending = vec![PatchBlending {
            mode,
            alpha_channel: 0,
            clamp: false,
        }];
        PatchRef {
            ref_idx: 0,
            x0: 1,
            y0: 1,
            width: 2,
            height: 2,
            targets: vec![PatchTarget { x, y, blending }],
        }
    }

    #[test]
    fn replace_copies_the_region() {
        let mut base = vec![plane(4, 4, 0.0)];
        let mut refp = plane(4, 4, 0.0);
        refp.data[4 + 1] = 5.0;
        apply_patch_ref(&mut base, &[refp], &one_target(PatchBlendMode::Replace, 2, 2), 1, &[]).unwrap();
        assert_eq!(base[0].data[2 * 4 + 2], 5.0);
        assert_eq!(base[0].data[0], 0.0);
    }

    #[test]
    fn add_is_clipped_at_the_frame_edge() {
        let mut base = vec![plane(4, 4, 1.0)];
        let refp = plane(4, 4, 2.0);
        apply_patch_ref(&mut base, &[refp], &one_target(PatchBlendMode::Add, 3, -1), 1, &[]).unwrap();
        assert_eq!(base[0].data[3], 3.0);
        assert_eq!(base[0].data[2], 1.0);
        assert_eq!(base[0].data[4 + 3], 1.0);
    }

    #[test]
    fn mul_clamps_when_asked() {
        let p = PixelBlend {
            mode: PatchBlendMode::Mul,
            clamp: true,
            is_alpha_channel: false,
            premultiplied: false,
        };
        assert_eq!(blend_pixel(&p, 2.0, 3.0, 0.0, 0.0), 2.0);
    }

    #[test]
    fn blend_above_with_opaque_new_alpha_gives_new_sample() {
        let p = PixelBlend {
            mode: PatchBlendMode::BlendAbove,
            clamp: false,
            is_alpha_channel: false,
            premultiplied: false,
        };
        assert!((blend_pixel(&p, 0.2, 0.9, 0.5, 1.0) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn channel_count_mismatch_is_an_error() {
        let mut base = vec![plane(2, 2, 0.0)];
        let refs = vec![plane(2, 2, 0.0), plane(2, 2, 0.0)];
        assert!(apply_patch_ref(&mut base, &refs, &one_target(PatchBlendMode::Replace, 0, 0), 1, &[]).is_err());
    }
}
