//! Animated images: every frame composed onto the full canvas, with its display time.

use crate::{Format, Image, RenderingIntent, Result, codecs::DecodeOptions, ops::Orientation, prelude::*};

/// One frame of an animation, already composed onto the full canvas (so all frames have the size of the image); the
/// pages of a multi-page TIFF are frames of their own sizes with a delay of 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub image: Image,
    /// Display time in milliseconds; 0 for still images.
    pub delay_ms: u32,
}

/// What happens to a placed frame's rectangle before the next frame is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisposeMode {
    /// Leave the pixels as they are.
    #[default]
    None,
    /// Clear the rectangle to transparent.
    Background,
}

/// How a placed frame is combined with the canvas below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    /// Alpha blending over the canvas.
    #[default]
    Over,
    /// Replace the pixels of the rectangle, alpha included.
    Source,
}

/// A frame written as given: a rectangle at an offset of the canvas with its own dispose and blend flags, for callers
/// that diff frames themselves (see [`encode_placed_frames`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedFrame {
    pub image: Image,
    pub x: u32,
    pub y: u32,
    /// Display time in milliseconds.
    pub delay_ms: u32,
    pub dispose: DisposeMode,
    pub blend: BlendMode,
}

/// Encodes an animation of `canvas` (width, height) from frames placed by the caller, without composing or comparing
/// them. WebP, WebP lossy, GIF, PNG (APNG) and JPEG XL (lossless and lossy; a delay of 0 becomes 1 ms) only; WebP offsets must be even (the container stores them halved). GIF frames get a
/// local palette each (median cut over 256 colours), alpha below 128 is transparent and `BlendMode::Source` with
/// transparent pixels is refused. `loops` is the repeat count (0 = forever).
pub fn encode_placed_frames(
    canvas: (u32, u32),
    frames: &[PlacedFrame],
    how: crate::Encode,
    loops: u16,
) -> Result<Vec<u8>> {
    match how {
        #[cfg(feature = "webp")]
        crate::Encode::Webp => crate::codecs::webp_encode_placed(canvas, frames, loops, None),
        #[cfg(feature = "webp")]
        crate::Encode::WebpLossy { quality } => crate::codecs::webp_encode_placed(canvas, frames, loops, Some(quality)),
        #[cfg(feature = "gif")]
        crate::Encode::Gif | crate::Encode::GifQuantized { .. } | crate::Encode::GifQuantizedWith { .. } => {
            crate::codecs::gif_encode_placed(canvas, frames, loops)
        }
        #[cfg(feature = "png")]
        crate::Encode::Png => crate::codecs::png_encode_placed(canvas, frames, loops),
        #[cfg(feature = "jxl")]
        crate::Encode::Jxl | crate::Encode::JxlLosslessWp | crate::Encode::JxlLossy { .. } => {
            crate::codecs::jxl_encode_placed(canvas, frames, loops, jxl_coder(how))
        }
        _ => {
            let _ = (canvas, frames, loops);
            Err(crate::Error::unsupported(
                "animation",
                "placed frames are written as WebP, GIF, PNG or JPEG XL only",
            ))
        }
    }
}

#[cfg(feature = "jxl")]
const fn jxl_coder(how: crate::Encode) -> crate::codecs::JxlCoder {
    use crate::codecs::JxlCoder;
    match how {
        crate::Encode::JxlLossy { quality } => JxlCoder::Lossy { quality },
        crate::Encode::JxlLosslessWp => JxlCoder::WeightedPredictor,
        _ => JxlCoder::Fast,
    }
}

#[cfg(any(
    feature = "png",
    feature = "webp",
    feature = "jxl",
    feature = "avif",
    feature = "heif"
))]
pub(crate) fn check_total(frames: usize, frame_bytes: u64, options: &DecodeOptions) -> Result<()> {
    let total = frames as u64 * frame_bytes;
    if total > options.limits.max_bytes {
        return Err(crate::Error::LimitExceeded {
            what: "animation bytes",
            value: total,
            limit: options.limits.max_bytes,
        });
    }
    Ok(())
}

/// Frames one after the other; JPEG XL, GIF, PNG (APNG) and WebP render each frame when it is asked for, AVIF and HEIF sequences are decoded one frame ahead on a helper thread, every other format decodes all frames first.
pub struct FrameIter {
    inner: FrameSource,
    finish: Finish,
}

/// What [`crate::Decode::orient`] and [`crate::Decode::to_srgb`] do to every frame of a file.
#[derive(Default)]
struct Finish {
    orientation: Option<Orientation>,
    icc: Option<Vec<u8>>,
    intent: RenderingIntent,
}

impl Finish {
    fn of_file(format: Format, bytes: &[u8], options: &DecodeOptions) -> Self {
        let read_by_page = format == Format::Tiff;
        if read_by_page || !(options.orient || options.to_srgb) {
            return Self::default();
        }
        let meta = crate::metadata(bytes).unwrap_or_default();
        let turned_by_us = options.orient && matches!(format, Format::Png | Format::Webp);
        Self {
            orientation: meta.orientation.filter(|_| turned_by_us),
            icc: meta.icc.filter(|_| options.to_srgb),
            intent: options.intent,
        }
    }

    fn apply(&self, frame: Frame) -> Frame {
        Frame {
            image: crate::decode::finish(frame.image, self.orientation, self.icc.as_deref(), self.intent),
            ..frame
        }
    }
}

/// Whether a file of this format can hold more than one frame that [`decode_frames`] reads.
pub(crate) const fn holds_frames(format: Format) -> bool {
    matches!(
        format,
        Format::Gif
            | Format::Png
            | Format::Webp
            | Format::Jxl
            | Format::Avif
            | Format::Heif
            | Format::Dds
            | Format::Tiff
    )
}

enum FrameSource {
    Eager(alloc::vec::IntoIter<Frame>),
    #[cfg(feature = "gif")]
    Gif(Box<crate::codecs::GifFrames>),
    #[cfg(feature = "png")]
    Png(Box<crate::codecs::PngFrames>),
    #[cfg(feature = "webp")]
    Webp(Box<crate::codecs::WebpFrames>),
    #[cfg(feature = "jxl")]
    Jxl(Box<crate::codecs::JxlFrames>),
    #[cfg(any(feature = "heif", feature = "avif"))]
    Sequence(Box<crate::codecs::SequenceFrames>),
}

impl FrameIter {
    pub(crate) fn decoded(frames: Vec<Frame>) -> Self {
        Self {
            inner: FrameSource::Eager(frames.into_iter()),
            finish: Finish::default(),
        }
    }
}

impl Iterator for FrameIter {
    type Item = Result<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = match &mut self.inner {
            FrameSource::Eager(frames) => frames.next().map(Ok),
            #[cfg(feature = "gif")]
            FrameSource::Gif(frames) => frames
                .next()
                .map(|frame| frame.map(|(image, delay_ms)| Frame { image, delay_ms })),
            #[cfg(feature = "png")]
            FrameSource::Png(frames) => frames.next(),
            #[cfg(feature = "webp")]
            FrameSource::Webp(frames) => frames.next(),
            #[cfg(feature = "jxl")]
            FrameSource::Jxl(frames) => frames.next(),
            #[cfg(any(feature = "heif", feature = "avif"))]
            FrameSource::Sequence(frames) => frames.next(),
        }?;
        Some(frame.map(|frame| self.finish.apply(frame)))
    }
}

pub(crate) fn frame_iter(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<FrameIter> {
    #[cfg(feature = "jxl")]
    if format == Format::Jxl {
        return Ok(FrameIter {
            inner: FrameSource::Jxl(Box::new(crate::codecs::jxl_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    #[cfg(feature = "avif")]
    if format == Format::Avif {
        return Ok(FrameIter {
            inner: FrameSource::Sequence(Box::new(crate::codecs::avif_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    #[cfg(feature = "heif")]
    if format == Format::Heif {
        return Ok(FrameIter {
            inner: FrameSource::Sequence(Box::new(crate::codecs::heif_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    #[cfg(feature = "gif")]
    if format == Format::Gif {
        return Ok(FrameIter {
            inner: FrameSource::Gif(Box::new(crate::codecs::gif_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    #[cfg(feature = "png")]
    if format == Format::Png {
        return Ok(FrameIter {
            inner: FrameSource::Png(Box::new(crate::codecs::png_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    #[cfg(feature = "webp")]
    if format == Format::Webp {
        return Ok(FrameIter {
            inner: FrameSource::Webp(Box::new(crate::codecs::webp_frame_iter(bytes, options)?)),
            finish: Finish::of_file(format, bytes, options),
        });
    }
    Ok(FrameIter::decoded(decode_frames(format, bytes, options)?))
}

pub(crate) fn decode_frames(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Frame>> {
    let frames: Result<Vec<Frame>> = match format {
        #[cfg(feature = "gif")]
        Format::Gif => crate::codecs::gif_frames(bytes, options),
        #[cfg(feature = "png")]
        Format::Png => crate::codecs::png_frames(bytes, options),
        #[cfg(feature = "webp")]
        Format::Webp => crate::codecs::webp_frames(bytes, options),
        #[cfg(feature = "jxl")]
        Format::Jxl => crate::codecs::jxl_frames(bytes, options),
        #[cfg(feature = "avif")]
        Format::Avif => crate::codecs::avif_frames(bytes, options),
        #[cfg(feature = "heif")]
        Format::Heif => crate::codecs::heif_frames(bytes, options),
        #[cfg(feature = "dds")]
        Format::Dds => Ok(crate::codecs::dds_pages(bytes, options)?
            .into_iter()
            .map(|image| Frame { image, delay_ms: 0 })
            .collect()),
        #[cfg(feature = "tiff")]
        Format::Tiff => Ok(crate::codecs::tiff_pages(bytes, options)?
            .into_iter()
            .map(|image| Frame { image, delay_ms: 0 })
            .collect()),
        _ => {
            let (image, _) = crate::codecs::decode(format, bytes, options)?;
            Ok(vec![Frame { image, delay_ms: 0 }])
        }
    };
    let finish = Finish::of_file(format, bytes, options);
    Ok(frames?.into_iter().map(|frame| finish.apply(frame)).collect())
}

/// Encodes an animation; `loops` is the repeat count of a GIF (0 = forever). GIF, PNG (APNG), WebP, JPEG XL (lossless and lossy; a delay of 0 becomes 1 ms) and AVIF (inter coded frames of at least 16x16 pixels, a delay of 0 becomes 1 ms) have animated encoders, TIFF writes one page per frame (any sizes, delays are dropped), ICO one entry per frame (each up to 256x256).
pub fn encode_frames(frames: &[Frame], how: crate::Encode, loops: u16) -> Result<Vec<u8>> {
    match how {
        #[cfg(feature = "gif")]
        crate::Encode::Gif => crate::codecs::gif_encode_frames(frames, loops),
        #[cfg(feature = "png")]
        crate::Encode::Png => crate::codecs::png_encode_frames(frames, loops),
        #[cfg(feature = "webp")]
        crate::Encode::Webp => crate::codecs::webp_encode_frames(frames, loops, None),
        #[cfg(feature = "webp")]
        crate::Encode::WebpLossy { quality } => crate::codecs::webp_encode_frames(frames, loops, Some(quality)),
        #[cfg(feature = "jxl")]
        crate::Encode::Jxl | crate::Encode::JxlLosslessWp | crate::Encode::JxlLossy { .. } => {
            crate::codecs::jxl_encode_frames(frames, loops, jxl_coder(how))
        }
        #[cfg(feature = "avif-encode")]
        crate::Encode::Avif { .. } | crate::Encode::AvifWith { .. } => {
            crate::codecs::avif_encode_frames(frames, how, loops)
        }
        #[cfg(feature = "ico")]
        crate::Encode::Ico | crate::Encode::IcoPng => crate::codecs::ico_encode_images(
            &frames.iter().map(|f| &f.image).collect::<Vec<_>>(),
            matches!(how, crate::Encode::IcoPng),
        ),
        #[cfg(feature = "tiff")]
        crate::Encode::Tiff | crate::Encode::TiffWith { .. } => {
            let compression = match how {
                crate::Encode::TiffWith { compression } => compression,
                _ => crate::TiffCompression::Deflate,
            };
            let images: Vec<&Image> = frames.iter().map(|f| &f.image).collect();
            crate::codecs::tiff_encode_pages(&images, compression)
        }
        _ => {
            let _ = (frames, loops);
            Err(crate::Error::unsupported(
                "animation",
                "no animated encoder for this format",
            ))
        }
    }
}

/// The repeat count stored in an animated file (0 = forever): the NETSCAPE extension of a GIF (1 when absent), `acTL`
/// of an APNG, `ANIM` of an animated WebP, the edit list of an AVIF or HEIF sequence. `None` when the file has no such field or is not one of those formats.
pub fn animation_loops(bytes: &[u8]) -> Option<u16> {
    match Format::detect(bytes)? {
        Format::Gif => gif_loops(bytes),
        Format::Png => png_loops(bytes),
        Format::Webp => webp_loops(bytes),
        #[cfg(feature = "jxl")]
        Format::Jxl => crate::codecs::jxl_loops(bytes),
        #[cfg(any(feature = "heif", feature = "avif"))]
        Format::Avif | Format::Heif => {
            crate::codecs::sequence_plays(bytes).map(|plays| u16::try_from(plays).unwrap_or(u16::MAX))
        }
        _ => None,
    }
}

fn gif_loops(b: &[u8]) -> Option<u16> {
    let packed = *b.get(10)?;
    let mut at = 13 + if packed & 0x80 != 0 { 3 << ((packed & 7) + 1) } else { 0 };
    while let Some(&introducer) = b.get(at) {
        match introducer {
            0x21 => {
                let label = *b.get(at + 1)?;
                at += 2;
                let first = usize::from(*b.get(at)?);
                if label == 0xFF && first == 11 && b.get(at + 1..at + 12)? == b"NETSCAPE2.0" {
                    let sub = b.get(at + 12..at + 17)?;
                    if sub[0] == 3 && sub[1] == 1 {
                        return Some(u16::from_le_bytes([sub[2], sub[3]]));
                    }
                }
                while let Some(&len) = b.get(at) {
                    at += 1 + usize::from(len);
                    if len == 0 {
                        break;
                    }
                }
            }
            _ => return Some(1),
        }
    }
    Some(1)
}

fn png_loops(b: &[u8]) -> Option<u16> {
    let mut at = 8;
    while let Some(head) = b.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        match &head[4..8] {
            b"acTL" => {
                let body = b.get(at + 8..at + 16)?;
                let plays = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                return Some(plays.min(u32::from(u16::MAX)) as u16);
            }
            b"IDAT" | b"IEND" => return None,
            _ => {}
        }
        at = at.checked_add(12)?.checked_add(len)?;
    }
    None
}

fn webp_loops(b: &[u8]) -> Option<u16> {
    let mut at = 12;
    while let Some(head) = b.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"ANIM" {
            let body = b.get(at + 8..at + 14)?;
            return Some(u16::from_le_bytes([body[4], body[5]]));
        }
        at = at.checked_add(8)?.checked_add(len + (len & 1))?;
    }
    None
}
