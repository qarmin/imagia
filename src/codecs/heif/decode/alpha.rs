//! Alpha planes that do not line up with the coded planes of their image and are attached to the finished RGBA picture.

use super::{CodecBackend, Decoder, MAX_DERIVATION_DEPTH, is_alpha_urn};
use crate::{
    codecs::heif::{
        container::{Item, OverlayInfo, Property},
        convert::yuv_to_rgba16,
        error::{Error, Result},
        image::{RgbaImage, RgbaImage16},
        transform::apply_transformative_properties,
    },
    prelude::*,
};

impl<B: CodecBackend> Decoder<'_, B> {
    /// The alpha plane of `item`: the first auxiliary image with an alpha type.
    pub(super) fn alpha_item(&self, item: &Item) -> Option<&Item> {
        let candidates = self.container.referrers(item.id, *b"auxl").into_iter();
        candidates.filter_map(|id| self.container.item(id)).find(|aux| {
            self.container
                .item_properties(aux)
                .any(|(p, _)| matches!(p, Property::AuxC { aux_type } if is_alpha_urn(aux_type)))
        })
    }

    /// The alpha plane of `item` when it can only be combined with the finished RGBA picture: the picture has no
    /// planes of its own (overlay, turned source), or the alpha plane is turned or cropped in another way.
    pub(super) fn detached_alpha(&self, item: &Item, depth: u8) -> Option<&Item> {
        let alpha = self.alpha_item(item)?;
        let own: Vec<_> = self.transforms(alpha).collect();
        let detached = &item.item_type == b"iovl"
            || !own.is_empty() && !own.into_iter().eq(self.transforms(item))
            || self.rgba_source(item, depth).is_some()
            || self.rgba_source(alpha, depth + 1).is_some();
        detached.then_some(alpha)
    }

    /// Cropping, rotation and mirroring of `item` in the order they are applied.
    pub(super) fn transforms<'s>(&'s self, item: &'s Item) -> impl Iterator<Item = &'s Property> {
        self.container
            .item_properties(item)
            .map(|(p, _)| p)
            .filter(|p| matches!(p, Property::Clap(_) | Property::Irot(_) | Property::Imir(_)))
    }

    /// Whether the decoded picture of `item` can have transparent pixels.
    pub(super) fn has_alpha(&self, item: &Item, depth: u8) -> bool {
        if depth > MAX_DERIVATION_DEPTH + 1 {
            return false;
        }
        self.alpha_item(item).is_some()
            || match &item.item_type {
                b"unci" => self.unci_has_alpha(item),
                // painting over an opaque canvas keeps it opaque
                b"iovl" => self
                    .container
                    .item_data(item)
                    .and_then(|data| OverlayInfo::parse(&data, 0))
                    .is_ok_and(|info| info.canvas_fill[3] != u16::MAX),
                b"grid" | b"iden" => self
                    .derivation_source(item)
                    .is_some_and(|source| self.has_alpha(source, depth + 1)),
                _ => false,
            }
    }

    /// Replaces the alpha of `picture`, the finished picture of `item`, with the samples of its plane `alpha`.
    pub(super) fn attach_alpha16(&self, picture: &mut RgbaImage16, item: &Item, alpha: &Item, depth: u8) -> Result<()> {
        let plane = self.detached_plane((picture.width, picture.height), item, alpha, depth)?;
        for (pixel, a) in picture.data.as_chunks_mut::<4>().0.iter_mut().zip(plane.alpha()) {
            pixel[3] = a;
        }
        Ok(())
    }

    /// [`Self::attach_alpha16`] for 8 bits per sample.
    pub(super) fn attach_alpha(&self, picture: &mut RgbaImage, item: &Item, alpha: &Item, depth: u8) -> Result<()> {
        let plane = self.detached_plane((picture.width, picture.height), item, alpha, depth)?;
        for (pixel, a) in picture.data.as_chunks_mut::<4>().0.iter_mut().zip(plane.alpha()) {
            pixel[3] = ((u32::from(a) * 255 + 32767) / 65535) as u8;
        }
        Ok(())
    }

    /// The picture of `alpha` as it covers the finished picture of `item`. A plane without transforms of its own
    /// follows those of `item`: some writers do not repeat them on the plane.
    fn detached_plane(&self, size: (u32, u32), item: &Item, alpha: &Item, depth: u8) -> Result<RgbaImage16> {
        let mut plane = self.alpha_picture(alpha, depth + 1)?;
        if self.transforms(alpha).next().is_none() {
            plane = transform16(plane, self.transforms(item))?;
        }
        if (plane.width, plane.height) != size {
            return Err(Error::Unsupported("alpha plane with a different size than the image"));
        }
        Ok(plane)
    }

    /// The alpha plane `item` in the fourth channel, after its transforms.
    fn alpha_picture(&self, item: &Item, depth: u8) -> Result<RgbaImage16> {
        let picture = if let Some(source) = self.rgba_source(item, depth) {
            self.alpha_picture(source, depth + 1)?
        } else {
            let plane = self.alpha_samples(item, depth)?;
            yuv_to_rgba16(&plane, Some(&plane))
        };
        transform16(picture, self.transforms(item))
    }
}

impl RgbaImage16 {
    fn alpha(&self) -> impl Iterator<Item = u16> {
        self.data.as_chunks::<4>().0.iter().map(|p| p[3])
    }
}

/// [`apply_transformative_properties`] at 16 bits: to the high and low bytes, which are pure permutations.
pub(super) fn transform16<'p>(
    picture: RgbaImage16,
    properties: impl Iterator<Item = &'p Property>,
) -> Result<RgbaImage16> {
    let properties: Vec<&Property> = properties.collect();
    if properties.is_empty() {
        return Ok(picture);
    }
    let half = |shift: u32| {
        let bytes = RgbaImage {
            width: picture.width,
            height: picture.height,
            data: picture.data.iter().map(|&v| (v >> shift) as u8).collect(),
        };
        apply_transformative_properties(bytes, properties.iter().copied())
    };
    let (high, low) = (half(8)?, half(0)?);
    let samples = high.data.iter().zip(&low.data);
    Ok(RgbaImage16 {
        width: high.width,
        height: high.height,
        data: samples.map(|(&h, &l)| u16::from(h) << 8 | u16::from(l)).collect(),
    })
}
