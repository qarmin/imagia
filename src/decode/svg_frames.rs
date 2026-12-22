//! The frames of an animated SVG, rendered one at a time.

use super::Decode;
use crate::{Error, Format, Frame, Result};

/// The most frames [`Decode::svg_frames`] and [`Decode::svg_frame_iter`] give.
pub const MAX_SVG_FRAMES: u32 = 4096;
const MS_PER_SECOND: f64 = 1000.0;

/// The frames of [`Decode::svg_frame_iter`]; every frame is rendered when it is asked for, so only one picture lives at a time.
#[derive(Debug, Clone)]
pub struct SvgFrames<'a> {
    decode: Decode<'a>,
    fps: f64,
    count: u32,
    next: u32,
    delay_ms: u32,
}

impl Iterator for SvgFrames<'_> {
    type Item = Result<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.count {
            return None;
        }
        let time = f64::from(self.next) / self.fps;
        self.next += 1;
        Some(self.decode.clone().svg_time(time).run().map(|image| Frame {
            image,
            delay_ms: self.delay_ms,
        }))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = (self.count - self.next) as usize;
        (left, Some(left))
    }
}

impl ExactSizeIterator for SvgFrames<'_> {}

impl<'a> Decode<'a> {
    /// SVG: the frames of an animated document (SMIL or CSS animations) at `fps` frames per second from time 0 to `seconds` or, when the animations end sooner, to their end (an endless animation is cut at `seconds`); a document without animation gives one frame. The delay of each frame is `1000 / fps` ms. At most [`MAX_SVG_FRAMES`] frames; more is an error. Non-SVG input is an error. See [`Decode::svg_frame_iter`] to render them one by one.
    pub fn svg_frames(self, fps: f64, seconds: f64) -> Result<Vec<Frame>> {
        self.svg_frame_iter(fps, seconds)?.collect()
    }

    /// Like [`Decode::svg_frames`] but the frames are rendered lazily by the iterator (each one parses the document again), for long animations that would not fit in memory as a list. The number of frames is known up front ([`ExactSizeIterator`]).
    pub fn svg_frame_iter(self, fps: f64, seconds: f64) -> Result<SvgFrames<'a>> {
        if !(fps.is_finite() && fps > 0.0 && seconds.is_finite() && seconds >= 0.0) {
            return Err(Error::InvalidArgument(
                "svg frame rate and duration must be positive".into(),
            ));
        }
        let format = match self.format {
            Some(f) => f,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        if format != Format::Svg {
            return Err(Error::InvalidArgument("svg frames need an SVG document".into()));
        }
        let end = self.svg_tree()?.animation_duration().map_or(0.0, |d| d.min(seconds));
        let count = (end * fps).ceil().max(1.0);
        if count > f64::from(MAX_SVG_FRAMES) {
            return Err(Error::InvalidArgument(format!(
                "{count} svg frames, at most {MAX_SVG_FRAMES}"
            )));
        }
        Ok(SvgFrames {
            decode: self,
            fps,
            count: count as u32,
            next: 0,
            delay_ms: (MS_PER_SECOND / fps).round() as u32,
        })
    }
}
