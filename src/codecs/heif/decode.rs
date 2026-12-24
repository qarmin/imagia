//! Codec-independent decoding pipeline: item resolution, grids, alpha, colour conversion and transforms.

#[cfg(not(feature = "rayon"))]
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(not(feature = "rayon"))]
use std::sync::mpsc;

mod alpha;

use alpha::transform16;

use crate::codecs::heif::{
    container::{Colr, Container, FourCc, GridInfo, Item, OverlayInfo, Property, Sequence, SequenceSample, UncC},
    convert::{yuv_to_rgba_threaded, yuv_to_rgba16},
    error::{Error, Limits, Result},
    image::{ColorInfo, RgbaImage, RgbaImage16, YuvImage},
    overlay,
    transform::{apply_transformative_properties, clap_rect, clap_size},
    uncompressed::{ALPHA, Y as LUMA},
};

/// How many derivations (`grid`, `iden`, alpha) may stand between a picture and its coded items.
const MAX_DERIVATION_DEPTH: u8 = 2;

/// A still-picture codec (HEVC for HEIC, AV1 for AVIF) plugged into the shared pipeline.
pub trait CodecBackend: Sync {
    fn handles(&self, item_type: FourCc) -> bool;

    /// `config` is the body of the `hvcC`/`av1C` property, `payload` the item data.
    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage>;

    /// What a damaged item still gives and how many of its leading rows are undamaged. The default is all or nothing.
    fn decode_partial(&self, config: &[u8], payload: &[u8]) -> Result<(YuvImage, u32)> {
        let picture = self.decode(config, payload)?;
        let rows = picture.height;
        Ok((picture, rows))
    }

    /// A decoder for the samples of an image sequence; it keeps the reference pictures between samples. Codecs
    /// without inter prediction support in this crate return `Unsupported`.
    fn sequence_decoder<'b>(&'b self, _config: &[u8]) -> Result<Box<dyn SequenceDecoder + 'b>> {
        Err(Error::Unsupported("image sequences"))
    }

    /// Whether the codec's own colour range signalling applies to alpha planes.
    /// HEVC (HEIF) alpha is always full range, AV1 (AVIF) alpha follows the sequence header range.
    fn alpha_honors_range(&self) -> bool {
        true
    }
}

/// Decodes the samples of one track of an image sequence in file order.
pub trait SequenceDecoder {
    fn decode(&mut self, payload: &[u8]) -> Result<YuvImage>;
}

/// Basic facts about the primary image, available without decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    /// Output size after `clap`, `irot` and `imir`.
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    /// Bits per channel from `pixi`, otherwise from the codec configuration of the item (or of the first grid tile).
    pub bit_depth: Option<u8>,
    /// The file is an image sequence without a primary item; only the first frame is decoded.
    pub is_sequence: bool,
    /// The codec configuration says 4:0:0 (no chroma), so the colour channels are all equal.
    pub monochrome: bool,
}

pub struct Decoder<'a, B> {
    container: Container<'a>,
    backend: B,
    limits: Limits,
}

impl<'a, B: CodecBackend> Decoder<'a, B> {
    pub fn new(data: &'a [u8], backend: B, limits: Limits) -> Result<Self> {
        Ok(Self {
            container: Container::parse(data, limits)?,
            backend,
            limits,
        })
    }

    pub const fn container(&self) -> &Container<'a> {
        &self.container
    }

    /// Decodes the primary image. A panic inside a codec (a bug triggered by hostile input) becomes an error.
    pub fn decode_primary(&self) -> Result<RgbaImage> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            match (self.container.primary_item, &self.container.sequence) {
                (None, Some(frame)) => self.decode_sequence_frame(frame),
                _ => self.decode_rgba(self.container.primary()?, 0),
            }
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
    }

    /// The base image, the gain map image and the raw ISO 21496-1 metadata of the first `tmap` item (derived image
    /// whose `dimg` references are the base and the gain map); `None` for files without one.
    pub fn decode_gain_map(&self) -> Result<Option<(RgbaImage, RgbaImage, Vec<u8>)>> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let Some(tmap) = self.container.items.iter().find(|i| &i.item_type == b"tmap") else {
                return Ok(None);
            };
            let refs: Vec<u32> = self.container.references_from(tmap.id, *b"dimg").collect();
            let [base, gain, ..] = refs[..] else {
                return Err(Error::Invalid("tmap item without a base and a gain map reference"));
            };
            let item = |id: u32| {
                self.container
                    .item(id)
                    .ok_or(Error::Invalid("tmap references a missing item"))
            };
            let metadata = self.container.item_data(tmap)?.into_owned();
            Ok(Some((
                self.decode_rgba(item(base)?, 0)?,
                self.decode_rgba(item(gain)?, 0)?,
                metadata,
            )))
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
    }

    /// The thumbnails of the primary image (items with a `thmb` reference to it), in file order.
    pub fn decode_thumbnails(&self) -> Result<Vec<RgbaImage>> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let primary = self.container.primary()?;
            let mut pixels = 0;
            self.container
                .referrers(primary.id, *b"thmb")
                .into_iter()
                .filter_map(|id| self.container.item(id))
                .map(|item| self.decode_related(item, &mut pixels))
                .collect()
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
    }

    /// One of several pictures that belong to the primary one; together they may have `Limits::max_pixels`.
    fn decode_related(&self, item: &Item, pixels: &mut u64) -> Result<RgbaImage> {
        let image = self.decode_rgba(item, 0)?;
        *pixels += u64::from(image.width) * u64::from(image.height);
        if *pixels > self.limits.max_pixels {
            return Err(Error::LimitExceeded("pixels of all thumbnails or auxiliary images"));
        }
        Ok(image)
    }

    /// The auxiliary images of the primary image other than its alpha plane (items with an `auxl` reference to it),
    /// with the URN of their `auxC` property (depth maps, gain maps, ...); empty URN when the property is missing.
    pub fn decode_auxiliary_images(&self) -> Result<Vec<(String, RgbaImage)>> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let primary = self.container.primary()?;
            let (mut out, mut pixels) = (Vec::new(), 0);
            for id in self.container.referrers(primary.id, *b"auxl") {
                let Some(item) = self.container.item(id) else { continue };
                let urn = self
                    .container
                    .find_property(item, |p| match p {
                        Property::AuxC { aux_type } => Some(aux_type.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                if is_alpha_urn(&urn) {
                    continue;
                }
                out.push((urn, self.decode_related(item, &mut pixels)?));
            }
            Ok(out)
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
    }

    /// The primary image at 16 bits for coded, grid and overlay items; `Unsupported` for sequences, where the caller
    /// falls back to [`Decoder::decode_primary`]. Cropping, rotation and mirroring are applied exactly as for the
    /// 8-bit picture (to its high and low bytes, which are pure permutations).
    pub fn decode_primary_16(&self) -> Result<RgbaImage16> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let item = self.container.primary()?;
            self.decode_rgba16(item, 0)
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
    }

    fn decode_rgba16(&self, item: &Item, depth: u8) -> Result<RgbaImage16> {
        let detached = self.detached_alpha(item, depth);
        let (wide, has_alpha) = if let Some(source) = self.rgba_source(item, depth) {
            (self.decode_rgba16(source, depth + 1)?, false)
        } else if &item.item_type == b"iovl" {
            (self.decode_overlay16(item, depth)?, false)
        } else {
            let planes = self.decode_planes(item, depth, detached.is_none())?;
            self.record_rows(item, depth, &planes);
            (
                yuv_to_rgba16(&planes.yuv, planes.alpha.as_ref()),
                planes.alpha.is_some(),
            )
        };
        let mut wide = transform16(wide, self.transforms(item))?;
        if let Some(alpha) = detached {
            match self.attach_alpha16(&mut wide, item, alpha, depth) {
                Err(_) if self.limits.partial => {}
                attached => attached?,
            }
        }
        if (has_alpha || detached.is_some()) && self.is_premultiplied(item) {
            unpremultiply16(&mut wide.data);
        }
        Ok(wide)
    }

    /// Tells [`crate::Decode::run_report`] about a damaged primary image, unless its rows are cropped or turned.
    fn record_rows(&self, item: &Item, depth: u8, planes: &Planes) {
        let primary = depth == 0 && self.container.primary_item == Some(item.id);
        if self.limits.partial && primary && self.transforms(item).next().is_none() {
            crate::report::record_rows(planes.valid_rows as usize, planes.yuv.height as usize);
        }
    }

    fn is_premultiplied(&self, item: &Item) -> bool {
        self.container.references_from(item.id, *b"prem").next().is_some()
    }

    fn decode_overlay16(&self, item: &Item, depth: u8) -> Result<RgbaImage16> {
        let (info, layers) = self.overlay_layers(item, depth)?;
        let mut canvas = overlay::canvas16(&info);
        let (mut painted, mut failure) = (layers.is_empty(), None);
        for (layer, &offset) in layers.into_iter().zip(&info.offsets) {
            match self.decode_rgba16(layer, depth + 1) {
                Ok(layer) => {
                    overlay::paint16(&mut canvas, &layer, offset);
                    painted = true;
                }
                Err(e) if self.limits.partial => failure = Some(e),
                Err(e) => return Err(e),
            }
        }
        failure.filter(|_| !painted).map_or(Ok(canvas), Err)
    }

    /// The frames of an image sequence one at a time, as RGBA with their duration in units of `timescale`; `None` for
    /// files without a sequence track the backend can decode.
    pub fn sequence_frames(&self) -> Result<Option<SequenceFrames<'_, 'a, B>>> {
        let Some(sequence) = self
            .container
            .sequence
            .as_ref()
            .filter(|s| self.backend.handles(s.codec))
        else {
            return Ok(None);
        };
        self.check_size(sequence.width, sequence.height)?;
        let colour = self.backend.sequence_decoder(&sequence.config)?;
        let alpha = sequence
            .alpha
            .as_ref()
            .map(|a| self.backend.sequence_decoder(&a.config))
            .transpose()?;
        Ok(Some(SequenceFrames {
            decoder: self,
            sequence,
            colour,
            alpha,
            index: 0,
        }))
    }

    /// First frame of an image sequence (files without a primary item), converted without alpha.
    fn decode_sequence_frame(&self, frame: &Sequence) -> Result<RgbaImage> {
        if !self.backend.handles(frame.codec) {
            return Err(Error::Unsupported("sequence codec"));
        }
        self.check_size(frame.width, frame.height)?;
        let yuv = self
            .backend
            .decode(&frame.config, self.container.sequence_sample(frame)?)?;
        Ok(yuv_to_rgba_threaded(&yuv, None, self.worker_threads()))
    }

    /// Full RGBA picture of an item: derived overlays are composed in RGBA, coded and grid items go through YUV.
    fn decode_rgba(&self, item: &Item, depth: u8) -> Result<RgbaImage> {
        let detached = self.detached_alpha(item, depth);
        let (rgba, has_alpha) = if let Some(source) = self.rgba_source(item, depth) {
            (self.decode_rgba(source, depth + 1)?, false)
        } else if &item.item_type == b"iovl" {
            (self.decode_overlay(item, depth)?, false)
        } else {
            let planes = self.decode_planes(item, depth, detached.is_none())?;
            self.record_rows(item, depth, &planes);
            let rgba = yuv_to_rgba_threaded(&planes.yuv, planes.alpha.as_ref(), self.worker_threads());
            (rgba, planes.alpha.is_some())
        };
        let mut rgba = apply_transformative_properties(rgba, self.transforms(item))?;
        if let Some(alpha) = detached {
            match self.attach_alpha(&mut rgba, item, alpha, depth) {
                Err(_) if self.limits.partial => {}
                attached => attached?,
            }
        }
        if (has_alpha || detached.is_some()) && self.is_premultiplied(item) {
            unpremultiply(&mut rgba.data);
        }
        Ok(rgba)
    }

    /// The source of an identity derivation (`iden`) whose finished picture is needed: it is cropped, turned or mirrored
    /// itself, which comes before the steps of `item`, or it has no planes that could be read in place of `item`.
    fn rgba_source(&self, item: &Item, depth: u8) -> Option<&Item> {
        if &item.item_type != b"iden" || depth > MAX_DERIVATION_DEPTH {
            return None;
        }
        let source = self.derivation_source(item)?;
        let finished = &source.item_type == b"iovl"
            || self.transforms(source).next().is_some()
            || self.detached_alpha(source, depth + 1).is_some()
            || self.rgba_source(source, depth + 1).is_some();
        finished.then_some(source)
    }

    /// The first image `item` is derived from.
    fn derivation_source(&self, item: &Item) -> Option<&Item> {
        let id = self.container.references_from(item.id, *b"dimg").next()?;
        self.container.item(id)
    }

    fn decode_overlay(&self, item: &Item, depth: u8) -> Result<RgbaImage> {
        let (info, layers) = self.overlay_layers(item, depth)?;
        let mut canvas = overlay::canvas(&info);
        let (mut painted, mut failure) = (layers.is_empty(), None);
        for (layer, &offset) in layers.into_iter().zip(&info.offsets) {
            match self.decode_rgba(layer, depth + 1) {
                Ok(layer) => {
                    overlay::paint(&mut canvas, &layer, offset);
                    painted = true;
                }
                Err(e) if self.limits.partial => failure = Some(e),
                Err(e) => return Err(e),
            }
        }
        failure.filter(|_| !painted).map_or(Ok(canvas), Err)
    }

    /// The description of the overlay `item` and its layers, none of which may lead to another overlay: every level
    /// would multiply the pictures to decode by [`Limits::max_grid_tiles`].
    fn overlay_layers(&self, item: &Item, depth: u8) -> Result<(OverlayInfo, Vec<&Item>)> {
        let ids: Vec<u32> = self.container.references_from(item.id, *b"dimg").collect();
        if ids.len() > self.limits.max_grid_tiles {
            return Err(Error::LimitExceeded("overlay layers"));
        }
        let info = OverlayInfo::parse(&self.container.item_data(item)?, ids.len())?;
        self.check_size(info.width, info.height)?;
        let mut layers = Vec::with_capacity(ids.len());
        for id in ids {
            let layer = self
                .container
                .item(id)
                .ok_or(Error::Invalid("missing overlay layer item"))?;
            let mut source = Some(layer);
            for _ in depth..=MAX_DERIVATION_DEPTH {
                source = source
                    .filter(|s| &s.item_type == b"iden")
                    .and_then(|s| self.derivation_source(s))
                    .or(source);
            }
            if source.is_some_and(|s| &s.item_type == b"iovl") {
                return Err(Error::Invalid("nested derived images"));
            }
            layers.push(layer);
        }
        Ok((info, layers))
    }

    /// Size and format of the primary image without decoding any pixels.
    pub fn info(&self) -> Result<ImageInfo> {
        let Some(item) = self.container.primary_item.and_then(|id| self.container.item(id)) else {
            let frame = self
                .container
                .sequence
                .as_ref()
                .ok_or(Error::Invalid("no image in file"))?;
            return Ok(ImageInfo {
                width: frame.width,
                height: frame.height,
                has_alpha: false,
                bit_depth: None,
                is_sequence: true,
                monochrome: false,
            });
        };
        let (mut width, mut height) = self.ispe(item).ok_or(Error::Invalid("missing ispe"))?;
        for (p, _) in self.container.item_properties(item) {
            match p {
                Property::Clap(c) => {
                    if let Ok(size) = clap_size(c) {
                        (width, height) = size;
                    }
                }
                Property::Irot(a) if a & 1 == 1 => core::mem::swap(&mut width, &mut height),
                _ => {}
            }
        }
        let first_tile = matches!(&item.item_type, b"grid" | b"iden")
            .then(|| self.derivation_source(item))
            .flatten();
        let bit_depth = self
            .container
            .find_property(item, |p| match p {
                Property::Pixi { bits_per_channel } => bits_per_channel.first().copied(),
                _ => None,
            })
            .or_else(|| self.configured_depth(first_tile.unwrap_or(item)));
        Ok(ImageInfo {
            width,
            height,
            has_alpha: self.has_alpha(item, 0),
            bit_depth,
            is_sequence: false,
            monochrome: self.is_monochrome(item, 0),
        })
    }

    /// Bits per sample stated by `av1C`, `hvcC` or `uncC`.
    fn configured_depth(&self, item: &Item) -> Option<u8> {
        self.container.find_property(item, |p| match p {
            Property::CodecConfig {
                kind: [b'a', b'v', b'1', b'C'],
                data,
            } => data.get(2).map(|b| match (b >> 6 & 1, b >> 5 & 1) {
                (0, _) => 8,
                (_, 0) => 10,
                _ => 12,
            }),
            Property::CodecConfig {
                kind: [b'h', b'v', b'c', b'C'],
                data,
            } => data.get(17).map(|b| (b & 7) + 8),
            Property::UncC(_) => self
                .unci_types(item)
                .iter()
                .filter(|&&(t, _)| t < ALPHA)
                .map(|&(_, depth)| depth)
                .max(),
            _ => None,
        })
    }

    /// 4:0:0 according to the `av1C` monochrome flag, the `hvcC` chroma format or the components of an `unci` item; a
    /// grid, whose tiles all have one format, and an identity derivation follow their first source.
    fn is_monochrome(&self, item: &Item, depth: u8) -> bool {
        if matches!(&item.item_type, b"grid" | b"iden") {
            return depth < MAX_DERIVATION_DEPTH
                && self
                    .derivation_source(item)
                    .is_some_and(|source| self.is_monochrome(source, depth + 1));
        }
        if &item.item_type == b"unci" {
            let types = self.unci_types(item);
            return types.iter().any(|&(t, _)| t <= LUMA) && types.iter().all(|&(t, _)| t <= LUMA || t >= ALPHA);
        }
        self.container
            .find_property(item, |p| match p {
                Property::CodecConfig {
                    kind: [b'a', b'v', b'1', b'C'],
                    data,
                } => Some(data.get(2).is_some_and(|b| b >> 4 & 1 == 1)),
                Property::CodecConfig {
                    kind: [b'h', b'v', b'c', b'C'],
                    data,
                } => Some(data.get(16).is_some_and(|b| b.trailing_zeros() >= 2)),
                _ => None,
            })
            .unwrap_or(false)
    }

    /// An `unci` item with an alpha component of its own.
    fn unci_has_alpha(&self, item: &Item) -> bool {
        &item.item_type == b"unci" && self.unci_types(item).iter().any(|&(t, _)| t == ALPHA)
    }

    /// Component type and bit depth of every stored component of an `unci` item.
    fn unci_types(&self, item: &Item) -> Vec<(u16, u8)> {
        let Some(unc) = self.container.find_property(item, |p| match p {
            Property::UncC(u) => Some(u),
            _ => None,
        }) else {
            return Vec::new();
        };
        let types = self.unci_definition(item, unc).unwrap_or_default();
        unc.components
            .iter()
            .filter_map(|c| Some((*types.get(usize::from(c.index))?, c.bit_depth)))
            .collect()
    }

    /// The component types of `cmpd`, or those a profile of a minimal `uncC` stands for.
    fn unci_definition(&self, item: &Item, unc: &UncC) -> Option<Vec<u16>> {
        let cmpd = self.container.find_property(item, |p| match p {
            Property::Cmpd(t) => Some(t.clone()),
            _ => None,
        });
        cmpd.or(match unc.profile.as_ref() {
            Some(b"rgb3") => Some(vec![4, 5, 6]),
            Some(b"rgba") => Some(vec![4, 5, 6, 7]),
            Some(b"abgr") => Some(vec![7, 6, 5, 4]),
            _ => None,
        })
    }

    fn check_size(&self, w: u32, h: u32) -> Result<()> {
        if u64::from(w) * u64::from(h) > self.limits.max_pixels {
            return Err(Error::LimitExceeded("image pixels"));
        }
        Ok(())
    }

    /// Decodes a coded or grid item to YUV plus its alpha plane, if any.
    fn decode_item(&self, item: &Item, depth: u8) -> Result<Planes> {
        self.decode_planes(item, depth, true)
    }

    /// [`Self::decode_item`], without looking for an alpha item unless `with_alpha`.
    fn decode_planes(&self, item: &Item, depth: u8, with_alpha: bool) -> Result<Planes> {
        if depth > MAX_DERIVATION_DEPTH {
            return Err(Error::Invalid("nested derived images"));
        }
        let mut valid_rows = None;
        let (mut yuv, tile_alpha) = if self.backend.handles(item.item_type) {
            let config = self
                .container
                .find_property(item, |p| match p {
                    Property::CodecConfig { data, .. } => Some(data.as_slice()),
                    _ => None,
                })
                .ok_or(Error::Invalid("missing codec configuration property"))?;
            if let Some((w, h)) = self.ispe(item) {
                self.check_size(w, h)?;
            }
            let payload = self.container.item_data(item)?;
            let yuv = match self.backend.decode(config, &payload) {
                Err(_) if self.limits.partial => {
                    let (yuv, rows) = self.backend.decode_partial(config, &payload)?;
                    valid_rows = Some(rows);
                    yuv
                }
                decoded => decoded?,
            };
            (yuv, None)
        } else if &item.item_type == b"grid" {
            let (yuv, alpha, rows) = self.decode_grid(item, depth)?;
            valid_rows = Some(rows);
            (yuv, alpha)
        } else if cfg!(feature = "jpeg") && &item.item_type == b"jpeg" {
            self.decode_jpeg(item)?
        } else if cfg!(feature = "jpeg2000") && &item.item_type == b"j2k1" {
            self.decode_j2k(item)?
        } else if &item.item_type == b"unci" {
            let (yuv, alpha, rows) = self.decode_uncompressed(item)?;
            valid_rows = Some(rows);
            (yuv, alpha)
        } else if &item.item_type == b"iden" {
            let source = self
                .derivation_source(item)
                .ok_or(Error::Invalid("iden without a source image"))?;
            let planes = self.decode_item(source, depth + 1)?;
            valid_rows = Some(planes.valid_rows);
            (planes.yuv, planes.alpha)
        } else {
            return Err(Error::Unsupported("primary item type"));
        };
        let nclx = if &item.item_type == b"jpeg" || &item.item_type == b"unci" {
            None
        } else {
            self.container.find_property(item, |p| match p {
                Property::Colr(c @ Colr::Nclx { .. }) => Some(c.clone()),
                _ => None,
            })
        };
        if let Some(Colr::Nclx {
            primaries,
            transfer,
            matrix,
            full_range,
        }) = nclx
        {
            yuv.color = ColorInfo {
                primaries,
                transfer,
                matrix,
                full_range,
            };
        }
        let own_alpha = match with_alpha.then(|| self.decode_alpha(item, depth)) {
            Some(Err(_)) if self.limits.partial => None,
            decoded => decoded.transpose()?.flatten(),
        };
        let alpha = own_alpha.or(tile_alpha);
        Ok(Planes {
            valid_rows: valid_rows.unwrap_or(yuv.height),
            yuv,
            alpha,
        })
    }

    fn worker_threads(&self) -> usize {
        crate::threading::resolve(self.limits.max_threads)
    }

    /// Decodes the grid tiles on a fixed pool of worker threads and hands them to `place` as they finish, in any order.
    /// When tiles fail, the error of the lowest-numbered one is returned.
    /// With `Limits::partial` a tile that fails is passed as `None` instead of ending the decode.
    fn for_each_tile(
        &self,
        ids: &[u32],
        depth: u8,
        mut place: impl FnMut(usize, Option<Planes>) -> Result<()>,
    ) -> Result<()> {
        let partial = self.limits.partial;
        let one = |id: u32| {
            let tile = (|| {
                let item = self
                    .container
                    .item(id)
                    .ok_or(Error::Invalid("missing grid tile item"))?;
                let mut planes = self.decode_item(item, depth)?;
                // a tile coded larger than its ispe carries a clap that trims it to the grid's tile size
                let clap = self.container.find_property(item, |p| match p {
                    Property::Clap(c) => Some(*c),
                    _ => None,
                });
                if let Some(clap) = clap {
                    let (left, top, w, h) = clap_rect(planes.yuv.width, planes.yuv.height, &clap)?;
                    if let Some(yuv) = planes.yuv.cropped(left, top, w, h) {
                        planes.yuv = yuv;
                        planes.alpha = planes.alpha.as_ref().and_then(|a| a.cropped(left, top, w, h));
                    }
                }
                Ok(planes)
            })();
            match tile {
                Ok(planes) => Ok(Some(planes)),
                Err(_) if partial => Ok(None),
                Err(e) => Err(e),
            }
        };
        let workers = self.worker_threads().min(ids.len());
        if workers <= 1 {
            for (n, &id) in ids.iter().enumerate() {
                place(n, one(id)?)?;
            }
            return Ok(());
        }
        Self::decode_tiles_parallel(ids, workers, &one, place)
    }

    #[cfg(feature = "rayon")]
    fn decode_tiles_parallel(
        ids: &[u32],
        workers: usize,
        one: &(impl Fn(u32) -> Result<Option<Planes>> + Sync),
        mut place: impl FnMut(usize, Option<Planes>) -> Result<()>,
    ) -> Result<()> {
        use rayon::prelude::*;
        for (batch, batch_ids) in ids.chunks(workers.max(1)).enumerate() {
            let decoded = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                batch_ids.par_iter().map(|&id| one(id)).collect::<Vec<_>>()
            }))
            .map_err(|_| Error::Invalid("decoder panicked on this input"))?;
            for (k, tile) in decoded.into_iter().enumerate() {
                place(batch * workers.max(1) + k, tile?)?;
            }
        }
        Ok(())
    }

    #[cfg(not(feature = "rayon"))]
    fn decode_tiles_parallel(
        ids: &[u32],
        workers: usize,
        one: &(impl Fn(u32) -> Result<Option<Planes>> + Sync),
        mut place: impl FnMut(usize, Option<Planes>) -> Result<()>,
    ) -> Result<()> {
        let next = AtomicUsize::new(0);
        let abort = AtomicBool::new(false);
        let (sender, receiver) = mpsc::channel();
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    let sender = sender.clone();
                    let (next, abort) = (&next, &abort);
                    scope.spawn(move || {
                        while !abort.load(Ordering::Relaxed) {
                            let n = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&id) = ids.get(n) else { break };
                            if sender.send((n, one(id))).is_err() {
                                break;
                            }
                        }
                    })
                })
                .collect();
            drop(sender);
            let mut first_error: Option<(usize, Error)> = None;
            let mut received = 0;
            for (n, result) in receiver {
                received += 1;
                let outcome = match result {
                    Ok(tile) if first_error.is_none() => place(n, tile),
                    Ok(_) => Ok(()),
                    Err(e) => Err(e),
                };
                if let Err(e) = outcome {
                    abort.store(true, Ordering::Relaxed);
                    if first_error.as_ref().is_none_or(|(m, _)| n < *m) {
                        first_error = Some((n, e));
                    }
                }
            }
            let panicked = handles.into_iter().map(|h| h.join().is_err()).fold(false, |a, b| a | b);
            match first_error {
                Some((_, e)) => Err(e),
                None if panicked || received < ids.len() => Err(Error::Invalid("decoder panicked on this input")),
                None => Ok(()),
            }
        })
    }

    #[cfg(feature = "jpeg")]
    fn decode_jpeg(&self, item: &Item) -> Result<(YuvImage, Option<YuvImage>)> {
        Ok((
            crate::codecs::heif::jpeg::decode(&self.container.item_data(item)?, self.limits.max_pixels)?,
            None,
        ))
    }

    #[cfg(feature = "jpeg2000")]
    fn decode_j2k(&self, item: &Item) -> Result<(YuvImage, Option<YuvImage>)> {
        let identity = self
            .container
            .find_property(item, |p| match p {
                Property::Colr(Colr::Nclx { matrix, .. }) => Some(*matrix == 0),
                _ => None,
            })
            .unwrap_or(false);
        crate::codecs::heif::j2k::decode(&self.container.item_data(item)?, self.limits.max_pixels, identity)
    }

    #[cfg(not(feature = "jpeg2000"))]
    #[expect(clippy::unused_self, reason = "mirrors the enabled variant")]
    fn decode_j2k(&self, _item: &Item) -> Result<(YuvImage, Option<YuvImage>)> {
        Err(Error::Unsupported("JPEG 2000 items (feature `jpeg2000`)"))
    }

    #[cfg(not(feature = "jpeg"))]
    #[expect(clippy::unused_self, reason = "mirrors the enabled variant")]
    fn decode_jpeg(&self, _item: &Item) -> Result<(YuvImage, Option<YuvImage>)> {
        Err(Error::Unsupported("JPEG items (feature `jpeg`)"))
    }

    /// Raw samples described by the `cmpd` and `uncC` properties; returns the planes, an optional alpha plane and the
    /// number of leading rows that were read.
    fn decode_uncompressed(&self, item: &Item) -> Result<(YuvImage, Option<YuvImage>, u32)> {
        let (w, h) = self.ispe(item).ok_or(Error::Invalid("unci without ispe"))?;
        self.check_size(w, h)?;
        let unc = self
            .container
            .find_property(item, |p| match p {
                Property::UncC(u) => Some(u),
                _ => None,
            })
            .ok_or(Error::Invalid("unci without uncC"))?;
        let cmpd = self
            .unci_definition(item, unc)
            .ok_or(Error::Invalid("unci without cmpd"))?;
        let raw = self.container.item_data(item)?;
        let data = match self.container.find_property(item, |p| match p {
            Property::CmpC(kind) => Some(*kind),
            _ => None,
        }) {
            None => raw,
            Some(kind) => {
                let base = item.extents.first().map_or(0, |e| e.offset);
                let units: Option<Vec<(u64, u64)>> = self
                    .container
                    .find_property(item, |p| match p {
                        Property::Icbr(r) => Some(r.clone()),
                        Property::Icef(r) => Some(r.iter().map(|&(o, s)| (o.saturating_add(base), s)).collect()),
                        _ => None,
                    })
                    .filter(|r| !r.is_empty());
                alloc::borrow::Cow::Owned(crate::codecs::heif::uncompressed::decompress(
                    kind,
                    &raw,
                    units.as_deref(),
                    base,
                    self.limits.max_item_bytes,
                )?)
            }
        };
        crate::codecs::heif::uncompressed::decode(unc, &cmpd, (w, h), &data, self.limits.partial)
    }

    fn ispe(&self, item: &Item) -> Option<(u32, u32)> {
        self.container.find_property(item, |p| match p {
            Property::Ispe { width, height } => Some((*width, *height)),
            _ => None,
        })
    }

    /// Returns the grid canvas, the composed alpha canvas when every tile carries its own alpha item, and the number of
    /// leading rows without damage.
    fn decode_grid(&self, item: &Item, depth: u8) -> Result<(YuvImage, Option<YuvImage>, u32)> {
        let grid = GridInfo::parse(&self.container.item_data(item)?)?;
        self.check_size(grid.width, grid.height)?;
        let count = grid.rows as usize * grid.columns as usize;
        if count > self.limits.max_grid_tiles {
            return Err(Error::LimitExceeded("grid tiles"));
        }
        let tiles: Vec<u32> = self.container.references_from(item.id, *b"dimg").collect();
        if tiles.len() != count {
            return Err(Error::Invalid("grid tile count differs from rows * columns"));
        }
        let mut out: Option<YuvImage> = None;
        let mut alpha_out: Option<YuvImage> = None;
        let mut all_alpha = true;
        let mut missing = Vec::new();
        let mut tile_size = (0, 0);
        let mut valid_rows = grid.height;
        self.for_each_tile(&tiles, depth + 1, |n, tile| {
            let Some(tile) = tile else {
                missing.push(n);
                return Ok(());
            };
            tile_size = (tile.yuv.width as usize, tile.yuv.height as usize);
            let dst = if let Some(d) = out.as_mut() {
                d
            } else {
                let mut d = YuvImage::new(grid.width, grid.height, tile.yuv.bit_depth, tile.yuv.chroma)?;
                d.color = tile.yuv.color;
                out.insert(d)
            };
            if (tile.yuv.bit_depth, tile.yuv.chroma) != (dst.bit_depth, dst.chroma) {
                return Err(Error::Unsupported("grid tiles with different formats"));
            }
            let (col, row) = (n % grid.columns as usize, n / grid.columns as usize);
            let (x0, y0) = (col * tile.yuv.width as usize, row * tile.yuv.height as usize);
            if tile.valid_rows < tile.yuv.height {
                valid_rows = valid_rows.min(y0 as u32 + tile.valid_rows);
            }
            blit(dst, &tile.yuv, x0, y0);
            match tile.alpha {
                Some(a) if all_alpha => {
                    let canvas = if let Some(c) = alpha_out.as_mut() {
                        c
                    } else {
                        let mut c = YuvImage::new(grid.width, grid.height, a.bit_depth, a.chroma)?;
                        c.color = a.color;
                        alpha_out.insert(c)
                    };
                    if (a.bit_depth, a.chroma) == (canvas.bit_depth, canvas.chroma) {
                        blit(canvas, &a, x0, y0);
                    } else {
                        all_alpha = false;
                    }
                }
                _ => all_alpha = false,
            }
            Ok(())
        })?;
        let mut image = out.ok_or(Error::Invalid("no decodable grid tile"))?;
        for &n in &missing {
            let (col, row) = (n % grid.columns as usize, n / grid.columns as usize);
            let (x0, y0) = (col * tile_size.0, row * tile_size.1);
            valid_rows = valid_rows.min(y0 as u32);
            fill_gray(&mut image, x0, y0, tile_size);
            if let Some(a) = alpha_out.as_mut() {
                fill_rect(a, 0, x0, y0, tile_size, (1 << a.bit_depth) - 1);
            }
        }
        Ok((image, if all_alpha { alpha_out } else { None }, valid_rows))
    }

    fn decode_alpha(&self, item: &Item, depth: u8) -> Result<Option<YuvImage>> {
        let Some(aux) = self.alpha_item(item) else {
            return Ok(None);
        };
        let alpha = self.alpha_samples(aux, depth + 1)?;
        let (w, h) = self.ispe(item).unwrap_or((alpha.width, alpha.height));
        if (alpha.width, alpha.height) != (w, h) {
            return Err(Error::Unsupported("alpha plane with a different size than the image"));
        }
        Ok(Some(alpha))
    }

    /// The planes of the alpha image `item`, of which the first counts.
    fn alpha_samples(&self, item: &Item, depth: u8) -> Result<YuvImage> {
        let Planes {
            yuv: mut alpha,
            valid_rows,
            ..
        } = self.decode_item(item, depth)?;
        if !self.backend.alpha_honors_range() {
            alpha.color.full_range = true;
        }
        if valid_rows < alpha.height {
            let missing = (alpha.width as usize, (alpha.height - valid_rows) as usize);
            let opaque = (1 << alpha.bit_depth) - 1;
            fill_rect(&mut alpha, 0, 0, valid_rows as usize, missing, opaque);
        }
        Ok(alpha)
    }
}

/// Frames of an image sequence, see [`Decoder::sequence_frames`].
pub struct SequenceFrames<'d, 'a, B> {
    decoder: &'d Decoder<'a, B>,
    sequence: &'d Sequence,
    colour: Box<dyn SequenceDecoder + 'd>,
    alpha: Option<Box<dyn SequenceDecoder + 'd>>,
    index: usize,
}

impl<B: CodecBackend> SequenceFrames<'_, '_, B> {
    pub fn timescale(&self) -> u32 {
        self.sequence.timescale
    }

    pub fn len(&self) -> usize {
        self.sequence.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sequence.samples.is_empty()
    }

    /// Whether the sequence has an alpha track.
    pub fn has_alpha(&self) -> bool {
        self.alpha.is_some()
    }

    fn decode_next(&mut self, sample: &SequenceSample) -> Result<RgbaImage> {
        let container = &self.decoder.container;
        let yuv = self.colour.decode(container.sample_bytes(sample.extent)?)?;
        let alpha = match (self.alpha.as_mut(), self.sequence.alpha.as_ref()) {
            (Some(decoder), Some(track)) => {
                let extent = *track.samples.get(self.index).ok_or(Error::Invalid("alpha sample"))?;
                let mut alpha = decoder.decode(container.sample_bytes(extent)?)?;
                if !self.decoder.backend.alpha_honors_range() {
                    alpha.color.full_range = true;
                }
                if (alpha.width, alpha.height) != (yuv.width, yuv.height) {
                    return Err(Error::Unsupported("alpha plane with a different size than the image"));
                }
                Some(alpha)
            }
            _ => None,
        };
        Ok(yuv_to_rgba_threaded(
            &yuv,
            alpha.as_ref(),
            self.decoder.worker_threads(),
        ))
    }
}

impl<B: CodecBackend> Iterator for SequenceFrames<'_, '_, B> {
    type Item = Result<(RgbaImage, u32)>;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.sequence.samples.get(self.index)?;
        let result = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| self.decode_next(sample)))
            .unwrap_or(Err(Error::Invalid("decoder panicked on this input")))
            .map(|rgba| (rgba, sample.duration));
        self.index = if result.is_err() { usize::MAX } else { self.index + 1 };
        Some(result)
    }
}

struct Planes {
    yuv: YuvImage,
    alpha: Option<YuvImage>,
    /// Leading rows read from undamaged data, all of them unless `Limits::partial` is set.
    valid_rows: u32,
}

/// Sets the area of `size` luma samples at (x0, y0) to mid gray, the chroma planes to their neutral value.
fn fill_gray(dst: &mut YuvImage, x0: usize, y0: usize, size: (usize, usize)) {
    let mid = 1u16 << (dst.bit_depth - 1);
    for p in 0..3 {
        fill_rect(dst, p, x0, y0, size, mid);
    }
}

/// Sets `plane` over the luma rectangle at (x0, y0) of `size`, clipped to the picture.
fn fill_rect(dst: &mut YuvImage, plane: usize, x0: usize, y0: usize, size: (usize, usize), value: u16) {
    let (sx, sy) = dst.chroma.shifts();
    let (dw, dh) = dst.plane_dims(plane);
    let (px, py, w, h) = if plane == 0 {
        (x0, y0, size.0, size.1)
    } else {
        (x0 >> sx, y0 >> sy, size.0 >> sx, size.1 >> sy)
    };
    let Some(data) = dst.planes.get_mut(plane) else { return };
    for row in py..(py + h).min(dh) {
        if let Some(line) = data.get_mut(row * dw + px.min(dw)..row * dw + (px + w).min(dw)) {
            line.fill(value);
        }
    }
}

/// Copies `tile` into `dst` at luma position (x0, y0), clipping at the destination edges.
fn blit(dst: &mut YuvImage, tile: &YuvImage, x0: usize, y0: usize) {
    let (sx, sy) = dst.chroma.shifts();
    for p in 0..3 {
        let (dw, dh) = dst.plane_dims(p);
        let (tw, th) = tile.plane_dims(p);
        let (px, py) = if p == 0 { (x0, y0) } else { (x0 >> sx, y0 >> sy) };
        let (Some(dplane), Some(tplane)) = (dst.planes.get_mut(p), tile.planes.get(p)) else {
            continue;
        };
        for row in 0..th.min(dh.saturating_sub(py)) {
            let n = tw.min(dw.saturating_sub(px));
            if let (Some(d), Some(s)) = (
                dplane.get_mut((py + row) * dw + px..(py + row) * dw + px + n),
                tplane.get(row * tw..row * tw + n),
            ) {
                d.copy_from_slice(s);
            }
        }
    }
}

/// Alpha URNs: AVIF/MIAF `...:alpha`, HEVC `urn:mpeg:hevc:2015:auxid:1`, legacy `urn:mpeg:mpegB:cicp:systems:auxiliary:alpha`.
fn is_alpha_urn(urn: &str) -> bool {
    urn.contains("alpha") || urn == "urn:mpeg:hevc:2015:auxid:1"
}

/// 16-bit variant of [`unpremultiply`].
fn unpremultiply16(data: &mut [u16]) {
    for px in data.as_chunks_mut::<4>().0 {
        if let [r, g, b, a] = px
            && *a != 0
            && *a != 65535
        {
            let a = u64::from(*a);
            for c in [r, g, b] {
                *c = ((u64::from(*c) * 65535 + a / 2) / a).min(65535) as u16;
            }
        }
    }
}

/// Converts premultiplied-alpha RGBA to straight alpha in place.
fn unpremultiply(data: &mut [u8]) {
    for px in data.as_chunks_mut::<4>().0 {
        if let [r, g, b, a] = px
            && *a != 0
            && *a != 255
        {
            let a = u32::from(*a);
            for c in [r, g, b] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{unpremultiply, unpremultiply16};

    #[test]
    fn unpremultiply16_restores_straight_colour() {
        let mut px = [20000u16, 0, 65535, 40000];
        unpremultiply16(&mut px);
        assert_eq!(px, [32768, 0, 65535, 40000]);
        let mut opaque = [1u16, 2, 3, 65535];
        unpremultiply16(&mut opaque);
        assert_eq!(opaque, [1, 2, 3, 65535]);
    }

    #[test]
    fn unpremultiply_restores_straight_colour() {
        let mut px = [50, 100, 0, 128, 9, 9, 9, 0, 7, 7, 7, 255];
        unpremultiply(&mut px);
        assert_eq!(px, [100, 199, 0, 128, 9, 9, 9, 0, 7, 7, 7, 255]);
    }
}
