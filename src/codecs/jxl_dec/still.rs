//! Still images: the frames of a codestream are rendered, composed on the canvas and the first visible one is converted to an `Image`. The colour encoding of XYB frames is applied by `colour.rs`.

use super::{
    Preamble,
    bitreader::BitReader,
    canvas::{canvas_layout, canvas_to_float, canvas_to_image, orient_float, output_bits},
    compose::Compositor,
    container,
    frame::{FrameHeader, FrameType, Toc},
    headers::ImageHeader,
    read_preamble,
    render::{Earlier, FrameCounts, LfFrames, render_frame},
    vardct::hf_dequant::SamplePlane,
};
use crate::{Error, FloatImage, Image, Result, codecs::DecodeOptions, prelude::*};

const CODEC: &str = "jxl";
/// EXIF orientations from this one on swap width and height.
const FIRST_TRANSPOSED_ORIENTATION: u32 = 5;

/// The visible frames of a codestream one at a time: each is rendered, composed on the canvas and converted when asked for.
pub(crate) struct FrameStream {
    body: Vec<u8>,
    at: usize,
    header: ImageHeader,
    icc: Option<Vec<u8>>,
    options: DecodeOptions,
    compositor: Compositor,
    lf_frames: LfFrames,
    counts: FrameCounts,
    finished: bool,
}

impl FrameStream {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let stream = container::codestream(bytes)?;
        let body = stream
            .strip_prefix(&[0xFF, 0x0A])
            .ok_or_else(|| {
                Error::corrupt(CODEC, "missing codestream signature").with_kind(crate::ErrorKind::BadHeader)
            })?
            .to_vec();
        let mut reader = BitReader::new(&body);
        let Preamble { header, icc } = read_preamble(&mut reader)?;
        options.limits.check(header.size.width, header.size.height, 4, 2)?;
        let compositor = Compositor::new(&header);
        let stream = Self {
            at: reader.bit_position() / 8,
            body,
            header,
            icc,
            options: *options,
            compositor,
            lf_frames: Default::default(),
            counts: FrameCounts::default(),
            finished: false,
        };
        if options.strict {
            stream.check_frames()?;
        }
        Ok(stream)
    }

    pub(crate) fn header(&self) -> &ImageHeader {
        &self.header
    }

    pub(crate) fn icc(&self) -> Option<&[u8]> {
        self.icc.as_deref()
    }

    /// The number of visible frames, from the frame headers alone.
    pub(crate) fn visible_frames(&self) -> usize {
        let mut at = self.at;
        let mut count = 0;
        while let Some(rest) = self.body.get(at..) {
            let mut reader = BitReader::new(rest);
            let Ok(header) = FrameHeader::parse(&mut reader, &self.header) else {
                break;
            };
            let Ok(toc) = Toc::parse(&mut reader, &header) else {
                break;
            };
            if header.is_visible() {
                count += 1;
            }
            at += reader.bit_position() / 8 + toc.total_size;
            if header.is_last {
                break;
            }
        }
        count
    }

    /// `Decode::strict`: every frame up to the last one is in the file and nothing follows it. Frames that this decoder
    /// does not support end the check.
    fn check_frames(&self) -> Result<()> {
        let truncated = || Error::corrupt(CODEC, "truncated frame").with_kind(crate::ErrorKind::Truncated);
        let mut at = self.at;
        loop {
            let mut reader = BitReader::new(self.body.get(at..).ok_or_else(truncated)?);
            let parsed = FrameHeader::parse(&mut reader, &self.header)
                .and_then(|header| Ok((Toc::parse(&mut reader, &header)?, header.is_last)));
            let (toc, is_last) = match parsed {
                Err(Error::Unsupported { .. }) => return Ok(()),
                parsed => parsed?,
            };
            at += reader.bit_position() / 8 + toc.total_size;
            if at > self.body.len() {
                return Err(truncated());
            }
            if is_last {
                break;
            }
        }
        if at < self.body.len() {
            return Err(Error::corrupt(CODEC, "data after the last frame"));
        }
        Ok(())
    }

    /// The next visible canvas (colour planes, then extra channels) and its duration in ticks; `None` after the last frame.
    fn next_canvas(&mut self) -> Result<Option<(Vec<SamplePlane>, u32)>> {
        while !self.finished {
            let rendered = render_frame(
                &self.body,
                self.at,
                &self.header,
                &self.options,
                &Earlier {
                    store: self.compositor.store(),
                    lf_frames: &self.lf_frames,
                    counts: self.counts,
                },
            )
            .inspect_err(|_| self.finished = true)?;
            self.counts = self.counts.including(&rendered.header);
            self.at += rendered.size;
            let (last, duration) = (rendered.header.is_last, rendered.header.duration);
            self.finished = last || self.at >= self.body.len();
            if rendered.header.frame_type == FrameType::LfFrame {
                let slot = self
                    .lf_frames
                    .get_mut(rendered.header.lf_level as usize - 1)
                    .ok_or_else(|| Error::corrupt(CODEC, "LF frame level"))?;
                *slot = rendered
                    .frame
                    .before_ct
                    .as_ref()
                    .and_then(|p| p.iter().take(3).cloned().collect::<Vec<_>>().try_into().ok());
            }
            let canvas = self
                .compositor
                .push(&rendered.header, rendered.frame)
                .inspect_err(|_| self.finished = true)?;
            if let Some(canvas) = canvas.filter(|_| last || duration > 0) {
                return Ok(Some((canvas, duration)));
            }
        }
        Ok(None)
    }

    pub(crate) fn next_image(&mut self) -> Result<Option<(Image, u32)>> {
        let Some((canvas, duration)) = self.next_canvas()? else {
            return Ok(None);
        };
        let image = canvas_to_image(&canvas, &self.header, self.options.threads)?;
        let image = match self.orientation() {
            Some(orientation) => image.apply_orientation(orientation),
            None => image,
        };
        Ok(Some((image, duration)))
    }

    /// Like `next_image`, but with the samples as floats in the output colour encoding, neither clamped nor rounded.
    pub(crate) fn next_float(&mut self) -> Result<Option<FloatImage>> {
        let Some((canvas, _)) = self.next_canvas()? else {
            return Ok(None);
        };
        let float = canvas_to_float(&canvas, &self.header)?;
        Ok(Some(match self.orientation() {
            Some(orientation) => orient_float(&float, orientation)?,
            None => float,
        }))
    }

    fn orientation(&self) -> Option<crate::ops::Orientation> {
        crate::ops::Orientation::from_exif(self.header.metadata.orientation as u16)
            .filter(|o| *o != crate::ops::Orientation::Normal)
    }
}

pub(crate) fn decode_still(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (image, _) = FrameStream::open(bytes, options)?
        .next_image()?
        .ok_or_else(|| Error::corrupt(CODEC, "no visible frame"))?;
    Ok(image)
}

/// Size and layout from the image header, the same as [`decode_still`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let stream = container::codestream(bytes).ok()?;
    let header = ImageHeader::parse(&mut BitReader::new(stream.strip_prefix(&[0xFF, 0x0A])?)).ok()?;
    let (mut width, mut height) = (header.size.width, header.size.height);
    if header.metadata.orientation >= FIRST_TRANSPOSED_ORIENTATION {
        core::mem::swap(&mut width, &mut height);
    }
    Some(crate::Info {
        format: crate::Format::Jxl,
        width,
        height,
        bits: output_bits(&header),
        channels: canvas_layout(&header).0.channels(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ColorType, Limits, Scale,
        codecs::jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder},
    };

    #[test]
    fn own_encoder_output_round_trips_through_decode_still() {
        let (w, h) = (17usize, 11usize);
        let data: Vec<u8> = (0..w * h * 4).map(|i| ((i * 7) % 251) as u8).collect();
        let mut file = Vec::new();
        JxlSimpleEncoder::new(&data, EncoderOptions::new(w, h, ColorSpace::RGBA, BitDepth::Eight))
            .encode(&mut file)
            .unwrap();
        let options = DecodeOptions {
            scale: Scale::default(),
            limits: Limits::default(),
            threads: 1,
            partial: false,
            ..Default::default()
        };
        let image = decode_still(&file, &options).unwrap();
        assert_eq!((image.width() as usize, image.height() as usize), (w, h));
        assert_eq!(image.color(), ColorType::Rgba);
        match image.pixels() {
            crate::Pixels::U8(v) => assert_eq!(v, &data),
            crate::Pixels::U16(_) => panic!("8-bit image expected"),
        }
    }
}
