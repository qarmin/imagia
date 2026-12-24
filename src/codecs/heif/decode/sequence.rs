//! Pictures of an image sequence track, with its alpha track.

use core::cmp::Ordering;

use super::{CodecBackend, Decoder, SequenceDecoder, config_box, config_depth, unpremultiply, unpremultiply16};
use crate::codecs::heif::{
    container::Sequence,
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
    /// The frames of an image sequence one at a time; `None` for files without a sequence track the backend can decode.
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
        let colour = TrackPictures::new(&self.backend, &sequence.config, &sequence.shown)?;
        let alpha = sequence
            .alpha
            .as_ref()
            .map(|a| TrackPictures::new(&self.backend, &a.config, &a.shown))
            .transpose()?;
        Ok(Some(SequenceFrames {
            decoder: self,
            sequence,
            colour,
            alpha,
            ended: false,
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
    colour: TrackPictures<'d>,
    alpha: Option<TrackPictures<'d>>,
    /// A picture failed to decode.
    ended: bool,
}

/// Pictures that may wait for one that is shown before them but decoded later (the largest `sps_max_num_reorder_pics`).
const MAX_REORDERED: usize = 16;

/// The pictures of one track in the order of presentation.
struct TrackPictures<'d> {
    decoder: Box<dyn SequenceDecoder + 'd>,
    /// Position of each sample in the order of presentation.
    shown: &'d [u32],
    /// The next sample to decode.
    next: usize,
    position: u32,
    /// Decoded samples with their pictures, `None` for one that is left out.
    waiting: Vec<(usize, Option<YuvImage>)>,
}

impl<'d> TrackPictures<'d> {
    fn new(backend: &'d impl CodecBackend, config: &[u8], shown: &'d [u32]) -> Result<Self> {
        Ok(Self {
            decoder: backend.sequence_decoder(config)?,
            shown,
            next: 0,
            position: 0,
            waiting: Vec::new(),
        })
    }

    /// The next picture with the index of its sample, whose data `sample` gives; `None` after the last one.
    fn advance<'s>(&mut self, sample: impl Fn(usize) -> Result<&'s [u8]>) -> Result<Option<(usize, YuvImage)>> {
        while (self.position as usize) < self.shown.len() {
            let ready = self
                .waiting
                .iter()
                .position(|&(index, _)| self.shown[index] == self.position);
            if let Some(at) = ready {
                self.position += 1;
                let (index, picture) = self.waiting.swap_remove(at);
                let Some(picture) = picture else { continue };
                return Ok(Some((index, picture)));
            }
            if self.waiting.len() > MAX_REORDERED {
                return Err(Error::Invalid("pictures too far from their place in the sequence"));
            }
            let picture = self.decoder.decode_shown(sample(self.next)?)?;
            self.waiting.push((self.next, picture));
            self.next += 1;
        }
        Ok(None)
    }
}

impl<B: CodecBackend> SequenceFrames<'_, '_, B> {
    pub fn timescale(&self) -> u32 {
        self.sequence.timescale
    }

    /// Samples of the track; leading pictures without their references are left out, so fewer frames may follow.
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

    /// The planes of the next picture and its duration, `None` after the last one.
    fn next_planes(&mut self) -> Result<Option<(YuvImage, Option<YuvImage>, u32)>> {
        let container = &self.decoder.container;
        let samples = &self.sequence.samples;
        let sample = |index: usize| samples.get(index).ok_or(Error::Invalid("sequence sample"));
        let next = self
            .colour
            .advance(|index| container.sample_bytes(sample(index)?.extent))?;
        let Some((index, mut yuv)) = next else { return Ok(None) };
        let duration = sample(index)?.duration;
        if let Some(color) = self.sequence.color {
            yuv.color = color;
        }
        let (Some(pictures), Some(track)) = (self.alpha.as_mut(), self.sequence.alpha.as_ref()) else {
            return Ok(Some((yuv, None, duration)));
        };
        let alpha = loop {
            let next = pictures.advance(|index| {
                let extent = track.samples.get(index).ok_or(Error::Invalid("alpha sample"))?;
                container.sample_bytes(*extent)
            })?;
            let (_, alpha) = next.ok_or(Error::Invalid("alpha track shorter than the colour track"))?;
            // either track may leave out leading pictures
            match pictures.position.cmp(&self.colour.position) {
                Ordering::Less => {}
                Ordering::Equal => break alpha,
                Ordering::Greater => return Err(Error::Invalid("missing alpha picture")),
            }
        };
        let alpha = self.decoder.checked_alpha(alpha, &yuv)?;
        Ok(Some((yuv, Some(alpha), duration)))
    }

    /// The next picture passed through `convert`; a failure (also a panic of the codec) ends the sequence.
    fn advance<T>(&mut self, convert: impl FnOnce(&Self, &YuvImage, Option<&YuvImage>, u32) -> T) -> Option<Result<T>> {
        if self.ended {
            return None;
        }
        let result = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let planes = self.next_planes()?;
            Ok(planes.map(|(yuv, alpha, duration)| convert(self, &yuv, alpha.as_ref(), duration)))
        }))
        .unwrap_or(Err(Error::Invalid("decoder panicked on this input")));
        self.ended = !matches!(result, Ok(Some(_)));
        result.transpose()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::heif::{Limits, container::FourCc};

    const COLOUR: u8 = 100;
    const ALPHA: u8 = 200;

    /// Pictures filled with the number of their sample above `COLOUR` or `ALPHA`; the first `left_out` of each are not shown.
    struct Numbered {
        left_out: [u8; 2],
    }

    struct NumberedTrack {
        first: u8,
        left_out: u8,
        count: u8,
    }

    impl CodecBackend for Numbered {
        fn handles(&self, _: FourCc) -> bool {
            true
        }

        fn decode(&self, _: &[u8], _: &[u8]) -> Result<YuvImage> {
            Err(Error::Unsupported("still"))
        }

        fn sequence_decoder<'b>(&'b self, config: &[u8]) -> Result<Box<dyn SequenceDecoder + 'b>> {
            const HVCC_CHROMA_FORMAT: usize = 16;
            let alpha = config[HVCC_CHROMA_FORMAT].is_multiple_of(4);
            Ok(Box::new(NumberedTrack {
                first: if alpha { ALPHA } else { COLOUR },
                left_out: self.left_out[usize::from(alpha)],
                count: 0,
            }))
        }

        fn alpha_honors_range(&self) -> bool {
            true
        }
    }

    impl SequenceDecoder for NumberedTrack {
        fn decode(&mut self, _: &[u8]) -> Result<YuvImage> {
            let mut picture = YuvImage::new(1, 1, 8, ChromaFormat::Monochrome)?;
            picture.planes[0] = vec![u16::from(self.first + self.count)];
            Ok(picture)
        }

        fn decode_shown(&mut self, payload: &[u8]) -> Result<Option<YuvImage>> {
            let picture = self.decode(payload)?;
            self.count += 1;
            Ok((self.count > self.left_out).then_some(picture))
        }
    }

    /// The colour and alpha of the pictures shown, and whether the sequence ended without an error.
    fn shown(left_out: [u8; 2]) -> (Vec<(u16, u16)>, bool) {
        let bytes = include_bytes!("../../../../tests/sequence_fixtures/alpha.heics");
        let decoder = Decoder::new(bytes, Numbered { left_out }, Limits::default()).unwrap();
        let mut frames = decoder.sequence_frames().unwrap().unwrap();
        let mut out = Vec::new();
        loop {
            match frames.next_planes() {
                Ok(Some((yuv, alpha, _))) => out.push((yuv.planes[0][0], alpha.unwrap().planes[0][0])),
                end => return (out, end.is_ok()),
            }
        }
    }

    #[test]
    fn pictures_left_out_of_one_track_do_not_shift_the_alpha() {
        assert_eq!(shown([0, 0]), (vec![(100, 200), (101, 201), (102, 202)], true));
        assert_eq!(shown([1, 1]), (vec![(101, 201), (102, 202)], true));
        assert_eq!(shown([2, 0]), (vec![(102, 202)], true));
        assert_eq!(shown([0, 1]), (vec![], false));
    }
}
