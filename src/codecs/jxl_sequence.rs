//! JPEG XL animations: frames placed on the canvas with an offset, a blend mode and reference slots, for the lossless and the lossy encoder.

use super::{
    jxl::{image_planes, raw_samples},
    jxl_enc::{EncoderOptions, JxlSimpleEncoder},
    jxl_lossy::{self, BitSink, ImageHead},
};
use crate::{BlendMode, ColorType, DisposeMode, Error, Frame, Image, Pixels, PlacedFrame, Result, prelude::*};

const CODEC: &str = "jxl";
/// `encode_frames` takes no thread count.
const THREADS: usize = 1;
/// Slot 0 is never written, so it stands for the transparent canvas; a shown frame saved in it would not be kept.
const EMPTY_SLOT: u8 = 0;
const CANVAS_SLOT: u8 = 1;
const MAX_SIDE: u32 = 1 << 24;
/// The fast lossless encoder refuses frames of a single column or row.
const FAST_MIN_SIDE: u32 = 2;
/// The invisible frame that clears a rectangle, and the shortest time a visible one can be shown.
const HIDDEN_MS: u32 = 0;
const SHORTEST_MS: u32 = 1;

const BLEND_REPLACE: u64 = 0;
const BLEND_OVER: u64 = 2;
/// (bits, offset) per selector of the offsets and sides of a cropped frame.
pub(crate) const CROP_DIST: [(u32, u32); 4] = [(8, 0), (11, 256), (14, 2304), (30, 18688)];
const DURATION_DIST: [(u32, u32); 4] = [(0, 0), (0, 1), (8, 0), (32, 0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// The fields of a frame header from `have_crop` to `save_before_ct`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FramePlace {
    /// `None` covers the canvas.
    crop: Option<Rect>,
    over: bool,
    source: u8,
    /// `None` in files without animation.
    duration_ms: Option<u32>,
    is_last: bool,
    save_as: u8,
}

impl FramePlace {
    pub(crate) const STILL: Self = Self {
        crop: None,
        over: false,
        source: EMPTY_SLOT,
        duration_ms: None,
        is_last: true,
        save_as: EMPTY_SLOT,
    };

    pub(crate) fn write(self, has_alpha: bool, out: &mut BitSink) {
        out.flag(self.crop.is_some());
        if let Some(rect) = self.crop {
            for offset in [rect.x, rect.y] {
                out.u32_dist(offset * 2, CROP_DIST); // signed values are zigzag coded
            }
            for side in [rect.width, rect.height] {
                out.u32_dist(side, CROP_DIST);
            }
        }
        let resets_canvas = self.crop.is_none() && !self.over;
        for _ in 0..=usize::from(has_alpha) {
            if self.over {
                out.put(2, BLEND_OVER);
                if has_alpha {
                    out.put(2, 0); // the first extra channel is the alpha
                    out.flag(false); // no clamping
                }
            } else {
                out.put(2, BLEND_REPLACE);
            }
            if !resets_canvas {
                out.put(2, u64::from(self.source));
            }
        }
        if let Some(duration) = self.duration_ms {
            out.u32_dist(duration, DURATION_DIST);
        }
        out.flag(self.is_last);
        if !self.is_last {
            out.put(2, u64::from(self.save_as));
            let kept = self.duration_ms == Some(HIDDEN_MS) || self.save_as != EMPTY_SLOT;
            if resets_canvas && kept {
                out.flag(false); // saved after the colour transform
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Coder {
    Fast,
    WeightedPredictor,
    Lossy { quality: u8 },
}

/// What every frame of the file shares.
struct Sheet {
    canvas: (u32, u32),
    color: ColorType,
    bits: u8,
    coder: Coder,
}

impl Sheet {
    /// The narrowest colour type and depth that hold every picture.
    fn new<'a>(
        canvas: (u32, u32),
        images: impl Iterator<Item = &'a Image> + Clone,
        transparent: bool,
        coder: Coder,
    ) -> Result<Self> {
        if canvas.0 == 0 || canvas.1 == 0 || canvas.0 > MAX_SIDE || canvas.1 > MAX_SIDE {
            return Err(Error::unsupported(CODEC, "canvas sides must be 1..=16777216"));
        }
        if images.clone().any(|i| i.color() == ColorType::Cmyk) {
            return Err(Error::unsupported(CODEC, "CMYK images"));
        }
        let gray = images
            .clone()
            .all(|i| matches!(i.color(), ColorType::Gray | ColorType::GrayAlpha));
        let alpha = transparent || images.clone().any(|i| i.color().has_alpha());
        let bits = images
            .map(Image::bits)
            .max()
            .ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
        Ok(Self {
            canvas,
            color: match (gray, alpha) {
                (true, false) => ColorType::Gray,
                (true, true) => ColorType::GrayAlpha,
                (false, false) => ColorType::Rgb,
                (false, true) => ColorType::Rgba,
            },
            bits: bits.max(8),
            coder,
        })
    }

    fn head(&self, loops: u16) -> Vec<u8> {
        jxl_lossy::image_header(&ImageHead {
            width: self.canvas.0 as usize,
            height: self.canvas.1 as usize,
            bits: self.bits,
            gray: matches!(self.color, ColorType::Gray | ColorType::GrayAlpha),
            alpha: self.color.has_alpha(),
            xyb: matches!(self.coder, Coder::Lossy { .. }),
            loops: Some(u32::from(loops)),
        })
    }

    fn convert(&self, image: &Image) -> Result<Image> {
        Ok(image.convert_bits(self.bits)?.to_color(self.color))
    }

    /// `None` when the frame covers the canvas.
    fn crop(&self, rect: Rect) -> Option<Rect> {
        ((rect.width, rect.height) != self.canvas).then_some(rect)
    }

    /// One frame with its header; `image` has the colour type and depth of the sheet.
    fn frame(&self, image: &Image, place: FramePlace) -> Result<Vec<u8>> {
        let (width, height) = (image.width() as usize, image.height() as usize);
        match self.coder {
            Coder::Fast if image.width().min(image.height()) >= FAST_MIN_SIDE => {
                let (space, depth, data) = raw_samples(image);
                let options = EncoderOptions::new(width, height, space, depth).with_bits(self.bits);
                JxlSimpleEncoder::new(&data, options)
                    .threads(THREADS)
                    .encode_frame(place)
                    .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))
            }
            Coder::Fast | Coder::WeightedPredictor => {
                let (planes, alpha) = image_planes(image);
                jxl_lossy::lossless::encode_frame(&planes, alpha.as_deref(), (width, height), self.bits, place, THREADS)
            }
            Coder::Lossy { quality } => {
                let (planes, alpha) = image_planes(image);
                jxl_lossy::encode_frame(
                    &planes,
                    alpha.as_deref(),
                    (width, height),
                    self.bits,
                    quality,
                    place,
                    THREADS,
                )
            }
        }
    }
}

/// Bounding box of the pixels that differ, at least two pixels wide and high where the canvas allows it.
fn changed_rect(before: &Image, after: &Image) -> Rect {
    let size = (after.width() as usize, after.height() as usize);
    let channels = after.color().channels();
    match (before.pixels(), after.pixels()) {
        (Pixels::U8(a), Pixels::U8(b)) => bounding_box(a, b, size, channels),
        (Pixels::U16(a), Pixels::U16(b)) => bounding_box(a, b, size, channels),
        _ => Rect {
            x: 0,
            y: 0,
            width: after.width(),
            height: after.height(),
        },
    }
}

fn bounding_box<T: PartialEq>(before: &[T], after: &[T], (width, height): (usize, usize), channels: usize) -> Rect {
    let (mut left, mut right, mut top, mut bottom) = (width, 0, height, 0);
    let rows = before
        .chunks_exact(width * channels)
        .zip(after.chunks_exact(width * channels));
    for (y, (a, b)) in rows.enumerate().filter(|(_, (a, b))| a != b) {
        let changed = |x: &usize| a[x * channels..][..channels] != b[x * channels..][..channels];
        left = (0..left).find(changed).unwrap_or(left);
        right = (right..width).rfind(changed).map_or(right, |last| last + 1);
        top = top.min(y);
        bottom = y + 1;
    }
    if bottom == 0 {
        (left, right, top, bottom) = (0, 1, 0, 1);
    }
    let widen = |start: usize, end: usize, limit: usize| {
        let size = (end - start).max((FAST_MIN_SIDE as usize).min(limit));
        (start.min(limit - size) as u32, size as u32)
    };
    let ((x, width), (y, height)) = (widen(left, right, width), widen(top, bottom, height));
    Rect { x, y, width, height }
}

/// Frames of the canvas size; every frame after the first stores the bounding box of the pixels that changed.
pub(crate) fn encode_frames(frames: &[Frame], loops: u16, coder: Coder) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let canvas = (first.image.width(), first.image.height());
    if frames.iter().any(|f| (f.image.width(), f.image.height()) != canvas) {
        return Err(Error::unsupported(CODEC, "all frames need the same size"));
    }
    let sheet = Sheet::new(canvas, frames.iter().map(|f| &f.image), false, coder)?;
    let mut out = sheet.head(loops);
    let mut before: Option<Image> = None;
    for (n, frame) in frames.iter().enumerate() {
        let image = sheet.convert(&frame.image)?;
        let crop = before
            .as_ref()
            .and_then(|before| sheet.crop(changed_rect(before, &image)));
        let place = FramePlace {
            crop,
            over: false,
            source: CANVAS_SLOT,
            duration_ms: Some(frame.delay_ms.max(SHORTEST_MS)),
            is_last: n + 1 == frames.len(),
            save_as: CANVAS_SLOT,
        };
        out.extend(match crop {
            Some(rect) => sheet.frame(&image.crop(rect.x, rect.y, rect.width, rect.height)?, place)?,
            None => sheet.frame(&image, place)?,
        });
        before = Some(image);
    }
    Ok(out)
}

/// Frames as the caller placed them; disposing to the background is a hidden frame that clears the rectangle.
pub(crate) fn encode_placed(canvas: (u32, u32), frames: &[PlacedFrame], loops: u16, coder: Coder) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    for f in frames {
        let fits =
            |offset: u32, size: u32, limit: u32| size > 0 && offset.checked_add(size).is_some_and(|end| end <= limit);
        if !fits(f.x, f.image.width(), canvas.0) || !fits(f.y, f.image.height(), canvas.1) {
            return Err(Error::unsupported(CODEC, "a frame does not fit the canvas"));
        }
    }
    let bare_canvas_shows = (first.image.width(), first.image.height()) != canvas
        || frames[..frames.len() - 1]
            .iter()
            .any(|f| f.dispose == DisposeMode::Background);
    let sheet = Sheet::new(canvas, frames.iter().map(|f| &f.image), bare_canvas_shows, coder)?;
    let mut out = sheet.head(loops);
    let mut source = EMPTY_SLOT;
    for (n, f) in frames.iter().enumerate() {
        let rect = Rect {
            x: f.x,
            y: f.y,
            width: f.image.width(),
            height: f.image.height(),
        };
        let is_last = n + 1 == frames.len();
        let kept = f.dispose == DisposeMode::None;
        let place = FramePlace {
            crop: sheet.crop(rect),
            over: f.blend == BlendMode::Over && f.image.color().has_alpha(),
            source,
            duration_ms: Some(f.delay_ms.max(SHORTEST_MS)),
            is_last,
            save_as: if kept { CANVAS_SLOT } else { EMPTY_SLOT },
        };
        out.extend(sheet.frame(&sheet.convert(&f.image)?, place)?);
        if kept {
            source = CANVAS_SLOT;
        } else if place.crop.is_none() {
            source = EMPTY_SLOT;
        } else if source != EMPTY_SLOT && !is_last {
            let samples = vec![0; rect.width as usize * rect.height as usize * sheet.color.channels()];
            let clear = Image::from_samples(rect.width, rect.height, sheet.bits, sheet.color, samples)?;
            let place = FramePlace {
                over: false,
                duration_ms: Some(HIDDEN_MS),
                save_as: CANVAS_SLOT,
                ..place
            };
            out.extend(sheet.frame(&clear, place)?);
        }
    }
    Ok(out)
}
