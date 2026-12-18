//! JPEG XL: the own fast modular encoder in `jxl_enc` (a port of zune-jpegxl, size close to libjxl effort 1), the own decoder in `jxl_dec` (lossless and lossy files).

use super::{
    DecodeOptions,
    jxl_dec::{
        headers::{ImageHeader, primaries, transfer, white_point},
        still::FrameStream,
    },
    jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder},
};
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jxl";

fn raw_samples(image: &Image) -> (ColorSpace, BitDepth, Vec<u8>) {
    let space = match image.color() {
        ColorType::Gray => ColorSpace::Luma,
        ColorType::GrayAlpha => ColorSpace::LumaA,
        ColorType::Rgb => ColorSpace::RGB,
        ColorType::Rgba | ColorType::Cmyk => ColorSpace::RGBA,
    };
    // 9-16 bit images go in as 16-bit: the stream keeps the values, a reader gets them back unscaled.
    let (depth, data) = match image.pixels() {
        crate::Pixels::U8(v) => (BitDepth::Eight, v.clone()),
        crate::Pixels::U16(v) => (BitDepth::Sixteen, v.iter().flat_map(|s| s.to_ne_bytes()).collect()),
    };
    (space, depth, data)
}

pub(crate) fn encode_lossy(image: &Image, quality: u8, threads: usize) -> Result<Vec<u8>> {
    if image.color() == ColorType::Cmyk {
        return Err(Error::unsupported(CODEC, "lossy encoding of CMYK images"));
    }
    let mut planes = image.planes();
    let alpha = image.color().has_alpha().then(|| planes.pop()).flatten();
    super::jxl_lossy::encode(
        &planes,
        alpha.as_deref(),
        image.width() as usize,
        image.height() as usize,
        image.bits(),
        quality,
        threads,
    )
}

/// Lossless with the weighted predictor and rANS (`jxl_lossy::lossless`): smaller than `encode`, slower.
pub(crate) fn encode_lossless_wp(image: &Image, threads: usize) -> Result<Vec<u8>> {
    if image.color() == ColorType::Cmyk {
        return Err(Error::unsupported(CODEC, "CMYK images"));
    }
    let mut planes = image.planes();
    let alpha = image.color().has_alpha().then(|| planes.pop()).flatten();
    super::jxl_lossy::lossless::encode(
        &planes,
        alpha.as_deref(),
        image.width() as usize,
        image.height() as usize,
        image.bits(),
        threads,
    )
}

pub(crate) fn encode(image: &Image, threads: usize) -> Result<Vec<u8>> {
    encode_with_cicp(image, None, threads)
}

/// The colour encoding of the file names `primaries` and `transfer` (CICP codes) instead of sRGB; the samples are stored unchanged.
pub(crate) fn encode_cicp(image: &Image, primaries: u8, transfer: u8, threads: usize) -> Result<Vec<u8>> {
    encode_with_cicp(image, Some((primaries, transfer)), threads)
}

fn encode_with_cicp(image: &Image, cicp: Option<(u8, u8)>, threads: usize) -> Result<Vec<u8>> {
    // 16-bit gray-alpha went through RGBA with the previous encoder, which dropped that alpha; kept so streams stay the same
    if image.color() == ColorType::GrayAlpha && image.bits() > 8 {
        return encode_with_cicp(&image.to_color(ColorType::Rgba), cicp, threads);
    }
    let (space, depth, data) = raw_samples(image);
    let mut options = EncoderOptions::new(image.width() as usize, image.height() as usize, space, depth);
    if let Some((primaries, transfer)) = cicp {
        options = options.with_cicp(primaries, transfer);
    }
    let mut out = Vec::new();
    JxlSimpleEncoder::new(&data, options)
        .threads(threads)
        .encode(&mut out)
        .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))?;
    Ok(out)
}

/// Lossless animation; every frame is converted to the colour type of the first and must share its size and depth.
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let color = match first.image.color() {
        ColorType::GrayAlpha if first.image.bits() > 8 => ColorType::Rgba,
        c => c,
    };
    let (w, h, bits) = (first.image.width(), first.image.height(), first.image.bits());
    let mut raw = Vec::with_capacity(frames.len());
    let mut shape = None;
    for f in frames {
        if (f.image.width(), f.image.height(), f.image.bits()) != (w, h, bits) {
            return Err(Error::unsupported(CODEC, "all frames need the same size and bit depth"));
        }
        let (space, depth, data) = raw_samples(&f.image.to_color(color));
        shape = Some((space, depth));
        raw.push((data, f.delay_ms));
    }
    let (space, depth) = shape.ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let options = EncoderOptions::new(w as usize, h as usize, space, depth);
    let refs: Vec<(&[u8], u32)> = raw.iter().map(|(d, ms)| (d.as_slice(), *ms)).collect();
    let mut out = Vec::new();
    JxlSimpleEncoder::encode_animation(options, &refs, u32::from(loops), &mut out)
        .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))?;
    Ok(out)
}

fn open(bytes: &[u8], options: &DecodeOptions) -> Result<FrameStream> {
    FrameStream::open(bytes, options)
}

/// Samples in the output colour encoding of the header: 0 to 1 for SDR images, outside of that range for HDR ones.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<crate::FloatImage> {
    let mut stream = open(bytes, options)?;
    let (w, h) = (stream.header().size.width, stream.header().size.height);
    options.limits.check(w, h, 4, 4)?;
    stream
        .next_float()?
        .ok_or_else(|| Error::corrupt(CODEC, "no visible frame"))
}

/// The ICC profile embedded in the codestream header (files with an enum colour encoding have none).
pub(crate) fn original_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    super::jxl_dec::read_header(bytes).ok()?.icc
}

/// The CICP code points of an enum colour encoding of the header (none for ICC profiles and custom primaries or curves).
pub(crate) fn original_cicp(bytes: &[u8]) -> Option<crate::Cicp> {
    let preamble = super::jxl_dec::read_header(bytes).ok()?;
    let colour = &preamble.header.metadata.colour;
    if colour.want_icc || colour.have_gamma {
        return None;
    }
    let primaries = match (colour.primaries, colour.white_point) {
        (primaries::SRGB, _) => 1,
        (primaries::BT2100, _) => 9,
        (primaries::P3, white_point::D65) => 12,
        (primaries::P3, _) => 11,
        _ => return None,
    };
    let transfer = match colour.transfer {
        transfer::BT709 => 1,
        transfer::LINEAR => 8,
        transfer::SRGB => 13,
        transfer::PQ => 16,
        transfer::DCI => 17,
        transfer::HLG => 18,
        _ => return None,
    };
    Some(crate::Cicp {
        primaries,
        transfer,
        matrix: 0,
        full_range: true,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    super::jxl_dec::still::decode_still(bytes, options)
}

fn delay_ms(header: &ImageHeader, ticks: u32) -> u32 {
    header.metadata.animation.map_or(0, |a| {
        if a.tps_numerator == 0 {
            0
        } else {
            u32::try_from(u64::from(ticks) * 1000 * u64::from(a.tps_denominator) / u64::from(a.tps_numerator))
                .unwrap_or(u32::MAX)
        }
    })
}

/// Every keyframe of the file composed onto the canvas, with its duration in milliseconds (0 for still images).
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let mut stream = open(bytes, options)?;
    let count = stream.visible_frames().max(1);
    let mut frames = Vec::new();
    while frames.len() < count {
        let (image, ticks) = match stream.next_image() {
            Ok(Some(rendered)) => rendered,
            Ok(None) => break,
            Err(_) if options.partial && !frames.is_empty() => break,
            Err(e) => return Err(e),
        };
        if frames.is_empty() {
            crate::animation::check_total(count, image.native_len() as u64, options)?;
        }
        frames.push(crate::Frame {
            image,
            delay_ms: delay_ms(stream.header(), ticks),
        });
    }
    if frames.is_empty() {
        return Err(Error::corrupt(CODEC, "no visible frame"));
    }
    Ok(frames)
}

/// Keyframes rendered one at a time, so a long animation never holds more than the frame in flight.
pub(crate) struct Frames {
    stream: FrameStream,
    options: DecodeOptions,
    index: usize,
    count: usize,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let stream = open(bytes, options)?;
        let count = stream.visible_frames().max(1);
        Ok(Self {
            stream,
            options: *options,
            index: 0,
            count,
        })
    }
}

impl Iterator for Frames {
    type Item = Result<crate::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let index = self.index;
        self.index += 1;
        let result = crate::error::guard(CODEC, || {
            let (image, ticks) = self
                .stream
                .next_image()?
                .ok_or_else(|| Error::corrupt(CODEC, "missing frame"))?;
            if index == 0 {
                crate::animation::check_total(self.count, image.native_len() as u64, &self.options)?;
            }
            Ok(crate::Frame {
                image,
                delay_ms: delay_ms(self.stream.header(), ticks),
            })
        });
        if result.is_err() {
            self.index = self.count;
        }
        Some(result)
    }
}

/// The repeat count of an animated file (0 = forever); `None` for still images.
pub(crate) fn loops(bytes: &[u8]) -> Option<u16> {
    let animation = super::jxl_dec::read_header(bytes).ok()?.header.metadata.animation?;
    Some(u16::try_from(animation.num_loops).unwrap_or(u16::MAX))
}
