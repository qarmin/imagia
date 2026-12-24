//! Pictures of an image sequence track, with its alpha track.

use super::{CodecBackend, Decoder, SequenceDecoder, config_box, config_depth, unpremultiply, unpremultiply16};
use crate::codecs::heif::{
    container::{Sequence, SequenceSample},
    convert::{yuv_to_rgba_threaded, yuv_to_rgba16},
    error::{Error, Result},
    image::{ChromaFormat, RgbaImage, RgbaImage16, YuvImage},
};

/// RGBA samples of a sequence picture: 16 bits when its colour or alpha has more than 8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SequenceSamples {
    Eight(RgbaImage),
    Sixteen(RgbaImage16),
}

/// One picture of an image sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequencePicture {
    pub samples: SequenceSamples,
    /// The picture is coded without chroma, so its colour channels are all equal.
    pub monochrome: bool,
    /// In units of [`SequenceFrames::timescale`].
    pub duration: u32,
}

/// The larger bit depth of the colour and alpha tracks by their codec configuration.
pub(super) fn track_depth(sequence: &Sequence) -> Option<u8> {
    let kind = config_box(sequence.codec);
    let alpha = sequence.alpha.as_ref().and_then(|a| config_depth(kind, &a.config));
    config_depth(kind, &sequence.config).max(alpha)
}

impl<'a, B: CodecBackend> Decoder<'a, B> {
    /// The frames of an image sequence one at a time; `None` for files without a sequence track the backend can decode, also when the backend lacks the inter prediction of the track and the file has a primary image instead.
    pub fn sequence_frames(&self) -> Result<Option<SequenceFrames<'_, 'a, B>>> {
        let Some(sequence) = self
            .container
            .sequence
            .as_ref()
            .filter(|s| self.backend.handles(s.codec))
            .filter(|s| s.all_sync || self.container.primary_item.is_none() || self.backend.decodes_inter())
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

    /// Whether the picture of the file is the first one of its sequence, for want of a primary item.
    pub(super) fn starts_with_sequence(&self) -> bool {
        self.container.primary_item.is_none() && self.container.sequence.is_some()
    }

    /// The first pictures of the tracks, which are coded like stills, so any backend reads them.
    fn first_frame(&self) -> Result<(YuvImage, Option<YuvImage>, bool)> {
        let sequence = self.container.sequence.as_ref();
        let sequence = sequence
            .filter(|s| self.backend.handles(s.codec))
            .ok_or(Error::Unsupported("sequence codec"))?;
        self.check_size(sequence.width, sequence.height)?;
        let mut yuv = self
            .backend
            .decode(&sequence.config, self.container.sequence_sample(sequence)?)?;
        if let Some(color) = sequence.color {
            yuv.color = color;
        }
        let Some(track) = &sequence.alpha else {
            return Ok((yuv, None, false));
        };
        let extent = *track.samples.first().ok_or(Error::Invalid("alpha sample"))?;
        let alpha = self
            .backend
            .decode(&track.config, self.container.sample_bytes(extent)?)?;
        let alpha = self.checked_alpha(alpha, &yuv)?;
        Ok((yuv, Some(alpha), track.premultiplied))
    }

    fn checked_alpha(&self, mut alpha: YuvImage, yuv: &YuvImage) -> Result<YuvImage> {
        if !self.backend.alpha_honors_range() {
            alpha.color.full_range = true;
        }
        if (alpha.width, alpha.height) != (yuv.width, yuv.height) {
            return Err(Error::Unsupported("alpha plane with a different size than the image"));
        }
        Ok(alpha)
    }

    pub(super) fn decode_first_frame(&self) -> Result<RgbaImage> {
        let (yuv, alpha, premultiplied) = self.first_frame()?;
        Ok(self.frame_rgba(&yuv, alpha.as_ref(), premultiplied))
    }

    pub(super) fn decode_first_frame16(&self) -> Result<RgbaImage16> {
        let (yuv, alpha, premultiplied) = self.first_frame()?;
        Ok(frame_rgba16(&yuv, alpha.as_ref(), premultiplied))
    }

    fn frame_rgba(&self, yuv: &YuvImage, alpha: Option<&YuvImage>, premultiplied: bool) -> RgbaImage {
        let mut rgba = yuv_to_rgba_threaded(yuv, alpha, self.worker_threads());
        if premultiplied {
            unpremultiply(&mut rgba.data);
        }
        rgba
    }
}

fn frame_rgba16(yuv: &YuvImage, alpha: Option<&YuvImage>, premultiplied: bool) -> RgbaImage16 {
    let mut rgba = yuv_to_rgba16(yuv, alpha);
    if premultiplied {
        unpremultiply16(&mut rgba.data);
    }
    rgba
}

/// Frames of an image sequence, see [`Decoder::sequence_frames`]. As an iterator it gives 8-bit pictures with their durations, [`Self::next_picture`] keeps deeper samples.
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

    /// Width and height stated by the track.
    pub fn size(&self) -> (u32, u32) {
        (self.sequence.width, self.sequence.height)
    }

    /// Bits per sample of the deeper of the colour and alpha tracks, when their configuration says so.
    pub fn bit_depth(&self) -> Option<u8> {
        track_depth(self.sequence)
    }

    /// Whether the sequence has an alpha track.
    pub fn has_alpha(&self) -> bool {
        self.alpha.is_some()
    }

    fn is_premultiplied(&self) -> bool {
        self.sequence.alpha.as_ref().is_some_and(|a| a.premultiplied)
    }

    fn decode_planes(&mut self, sample: &SequenceSample) -> Result<(YuvImage, Option<YuvImage>)> {
        let container = &self.decoder.container;
        let mut yuv = self.colour.decode(container.sample_bytes(sample.extent)?)?;
        if let Some(color) = self.sequence.color {
            yuv.color = color;
        }
        let (Some(decoder), Some(track)) = (self.alpha.as_mut(), self.sequence.alpha.as_ref()) else {
            return Ok((yuv, None));
        };
        let extent = *track.samples.get(self.index).ok_or(Error::Invalid("alpha sample"))?;
        let alpha = decoder.decode(container.sample_bytes(extent)?)?;
        let alpha = self.decoder.checked_alpha(alpha, &yuv)?;
        Ok((yuv, Some(alpha)))
    }

    /// The next sample passed through `convert`; a failure (also a panic of the codec) ends the sequence.
    fn advance<T>(&mut self, convert: impl FnOnce(&Self, &YuvImage, Option<&YuvImage>, u32) -> T) -> Option<Result<T>> {
        let sample = self.sequence.samples.get(self.index)?;
        let result = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let (yuv, alpha) = self.decode_planes(sample)?;
            Ok(convert(self, &yuv, alpha.as_ref(), sample.duration))
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")));
        self.index = if result.is_err() { usize::MAX } else { self.index + 1 };
        Some(result)
    }

    pub fn next_picture(&mut self) -> Option<Result<SequencePicture>> {
        self.advance(|frames, yuv, alpha, duration| {
            let premultiplied = frames.is_premultiplied();
            let deep = yuv.bit_depth > 8 || alpha.is_some_and(|a| a.bit_depth > 8);
            SequencePicture {
                samples: if deep {
                    SequenceSamples::Sixteen(frame_rgba16(yuv, alpha, premultiplied))
                } else {
                    SequenceSamples::Eight(frames.decoder.frame_rgba(yuv, alpha, premultiplied))
                },
                monochrome: yuv.chroma == ChromaFormat::Monochrome,
                duration,
            }
        })
    }
}

impl<B: CodecBackend> Iterator for SequenceFrames<'_, '_, B> {
    type Item = Result<(RgbaImage, u32)>;

    fn next(&mut self) -> Option<Self::Item> {
        self.advance(|frames, yuv, alpha, duration| {
            let rgba = frames.decoder.frame_rgba(yuv, alpha, frames.is_premultiplied());
            (rgba, duration)
        })
    }
}
