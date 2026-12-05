//! JPEG XL lossless: the own fast modular encoder in `jxl_enc` (a port of zune-jpegxl, size close to libjxl effort 1), jxl-oxide decodes
//! (lossy files too). jxl-encoder is not used: jxl-oxide cannot read its effort 3+ output.

use std::io::Cursor;

use super::DecodeOptions;
use super::jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder};
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jxl";

fn raw_samples(image: &Image) -> (ColorSpace, BitDepth, Vec<u8>) {
    let space = match image.color() {
        ColorType::Gray => ColorSpace::Luma,
        ColorType::GrayAlpha => ColorSpace::LumaA,
        ColorType::Rgb => ColorSpace::RGB,
        ColorType::Rgba => ColorSpace::RGBA,
    };
    // 9-16 bit images go in as 16-bit: the stream keeps the values, a reader gets them back unscaled.
    let (depth, data) = match image.pixels() {
        crate::Pixels::U8(v) => (BitDepth::Eight, v.clone()),
        crate::Pixels::U16(v) => (BitDepth::Sixteen, v.iter().flat_map(|s| s.to_ne_bytes()).collect()),
    };
    (space, depth, data)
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

/// Width and height from the size header, read before jxl-oxide gets to allocate for them.
fn header_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let codestream = if bytes.starts_with(&[0xFF, 0x0A]) {
        bytes
    } else {
        let mut at = 0usize;
        loop {
            let head = bytes.get(at..at + 8)?;
            let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let body = bytes.get(at + 8..)?;
            match &head[4..8] {
                b"jxlc" => break body,
                b"jxlp" => break body.get(4..)?,
                _ => {}
            }
            if size < 8 {
                return None;
            }
            at = at.checked_add(size)?;
        }
    };
    let data = codestream.strip_prefix(&[0xFF, 0x0A])?;
    let mut pos = 0usize;
    let mut read = |n: usize| -> Option<u32> {
        let mut v = 0u64;
        for i in 0..n {
            let byte = *data.get(pos / 8)?;
            v |= u64::from((byte >> (pos % 8)) & 1) << i;
            pos += 1;
        }
        Some(v as u32)
    };
    let side = |read: &mut dyn FnMut(usize) -> Option<u32>, small: bool| -> Option<u32> {
        if small {
            return Some((read(5)? + 1) * 8);
        }
        Some(match read(2)? {
            0 => read(9)? + 1,
            1 => read(13)? + 1,
            2 => read(18)? + 1,
            _ => read(30)? + 1,
        })
    };
    let small = read(1)? == 1;
    let height = side(&mut read, small)?;
    let ratio = read(3)?;
    let width = if ratio == 0 {
        side(&mut read, small)?
    } else {
        let (num, den) = [(1u64, 1u64), (12, 10), (4, 3), (3, 2), (16, 9), (5, 4), (2, 1)][(ratio as usize - 1).min(6)];
        u32::try_from(u64::from(height) * num / den).ok()?
    };
    Some((width, height))
}

fn check_header(bytes: &[u8], options: &DecodeOptions) -> Result<()> {
    match header_size(bytes) {
        Some((w, h)) => options.limits.check(w, h, 4, 2),
        None => Ok(()),
    }
}

fn open(bytes: &[u8]) -> Result<jxl_oxide::JxlImage> {
    jxl_oxide::JxlImage::builder()
        .pool(jxl_oxide::JxlThreadPool::none())
        .read(Cursor::new(bytes))
        .map_err(|e| Error::corrupt(CODEC, e))
}

/// The samples of one rendered frame, mapped back to the stream's bit depth.
fn frame_image(image: &jxl_oxide::JxlImage, index: usize, options: &DecodeOptions) -> Result<(Image, u32)> {
    let (w, h) = (image.width(), image.height());
    let bits = image.image_header().metadata.bit_depth.bits_per_sample();
    let render = image.render_frame(index).map_err(|e| Error::corrupt(CODEC, e))?;
    let duration = render.duration();
    let mut stream = render.stream();
    let color = match stream.channels() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    options.limits.check(w, h, color.channels(), 2)?;
    let mut buf = vec![0_u16; w as usize * h as usize * color.channels()];
    let written = stream.write_to_buffer(&mut buf);
    if written != buf.len() {
        return Err(Error::corrupt(CODEC, format!("{written} of {} samples", buf.len())));
    }
    // jxl-oxide hands out full-range 16-bit samples; map them back to the stream's bit depth.
    let bits = bits.clamp(1, 16) as u8;
    let max = u32::from(crate::max_value(bits));
    let samples = buf
        .into_iter()
        .map(|v| ((u32::from(v) * max + 32767) / 65535) as u16)
        .collect();
    Ok((Image::from_samples(w, h, bits, color, samples)?, duration))
}

/// Samples as rendered by jxl-oxide: 0 to 1 for SDR images, outside of that range for HDR ones.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<crate::FloatImage> {
    check_header(bytes, options)?;
    let image = open(bytes)?;
    let (w, h) = (image.width(), image.height());
    let render = image.render_frame(0).map_err(|e| Error::corrupt(CODEC, e))?;
    let mut stream = render.stream();
    let color = match stream.channels() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    options.limits.check(w, h, color.channels(), 4)?;
    let mut buf = vec![0_f32; w as usize * h as usize * color.channels()];
    let written = stream.write_to_buffer(&mut buf);
    if written != buf.len() {
        return Err(Error::corrupt(CODEC, format!("{written} of {} samples", buf.len())));
    }
    crate::FloatImage::new(w, h, color, buf)
}

/// The ICC profile embedded in the codestream header (files with an enum colour encoding have none).
pub(crate) fn original_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    open(bytes).ok()?.original_icc().map(<[u8]>::to_vec)
}

/// The CICP code points of an enum colour encoding of the header (none for ICC profiles and custom primaries or curves).
pub(crate) fn original_cicp(bytes: &[u8]) -> Option<crate::Cicp> {
    let image = open(bytes).ok()?;
    let encoding = &image.image_header().metadata.colour_encoding;
    let [primaries, transfer, matrix, range] = encoding.cicp()?;
    // jxl-image maps every P3 to CICP 11, but with a D65 white point these are the Display P3 primaries (12)
    let display_p3 = matches!(
        encoding,
        jxl_oxide::color::ColourEncoding::Enum(e)
            if e.primaries == jxl_oxide::color::Primaries::P3 && e.white_point == jxl_oxide::color::WhitePoint::D65
    );
    let primaries = if display_p3 { 12 } else { primaries };
    Some(crate::Cicp {
        primaries: u16::from(primaries),
        transfer: u16::from(transfer),
        matrix: u16::from(matrix),
        full_range: range != 0,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    check_header(bytes, options)?;
    let image = open(bytes)?;
    Ok(frame_image(&image, 0, options)?.0)
}

/// Every keyframe of the file composed onto the canvas, with its duration in milliseconds (0 for still images).
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    check_header(bytes, options)?;
    let image = open(bytes)?;
    let ticks = image
        .image_header()
        .metadata
        .animation
        .as_ref()
        .map(|a| (u64::from(a.tps_numerator), u64::from(a.tps_denominator)));
    let count = image.num_loaded_keyframes().max(1);
    let mut frames = Vec::new();
    for index in 0..count {
        let (frame, duration) = match frame_image(&image, index, options) {
            Ok(rendered) => rendered,
            Err(_) if options.partial && !frames.is_empty() => break,
            Err(e) => return Err(e),
        };
        if index == 0 {
            crate::animation::check_total(count, frame.native_len() as u64, options)?;
        }
        let delay_ms = ticks.map_or(0, |(numerator, denominator)| {
            if numerator == 0 {
                0
            } else {
                u32::try_from(u64::from(duration) * 1000 * denominator / numerator).unwrap_or(u32::MAX)
            }
        });
        frames.push(crate::Frame { image: frame, delay_ms });
    }
    Ok(frames)
}

/// Keyframes rendered one at a time, so a long animation never holds more than the frame in flight.
pub(crate) struct Frames {
    image: jxl_oxide::JxlImage,
    ticks: Option<(u64, u64)>,
    options: DecodeOptions,
    index: usize,
    count: usize,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        check_header(bytes, options)?;
        let image = open(bytes)?;
        let ticks = image
            .image_header()
            .metadata
            .animation
            .as_ref()
            .map(|a| (u64::from(a.tps_numerator), u64::from(a.tps_denominator)));
        let count = image.num_loaded_keyframes().max(1);
        Ok(Self {
            image,
            ticks,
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
            let (frame, duration) = frame_image(&self.image, index, &self.options)?;
            if index == 0 {
                crate::animation::check_total(self.count, frame.native_len() as u64, &self.options)?;
            }
            let delay_ms = self.ticks.map_or(0, |(numerator, denominator)| {
                if numerator == 0 {
                    0
                } else {
                    u32::try_from(u64::from(duration) * 1000 * denominator / numerator).unwrap_or(u32::MAX)
                }
            });
            Ok(crate::Frame { image: frame, delay_ms })
        });
        if result.is_err() {
            self.index = self.count;
        }
        Some(result)
    }
}

/// The repeat count of an animated file (0 = forever); `None` for still images.
pub(crate) fn loops(bytes: &[u8]) -> Option<u16> {
    let image = open(bytes).ok()?;
    let header = image.image_header().metadata.animation.as_ref()?;
    Some(u16::try_from(header.num_loops).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::header_size;

    struct Bits {
        bytes: Vec<u8>,
        pos: usize,
    }

    impl Bits {
        fn put(&mut self, value: u32, n: usize) {
            for i in 0..n {
                if self.pos.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                let bit = ((value >> i) & 1) as u8;
                *self.bytes.last_mut().unwrap() |= bit << (self.pos % 8);
                self.pos += 1;
            }
        }
    }

    fn codestream(build: impl FnOnce(&mut Bits)) -> Vec<u8> {
        let mut bits = Bits { bytes: Vec::new(), pos: 0 };
        build(&mut bits);
        let mut out = vec![0xFF, 0x0A];
        out.extend(bits.bytes);
        out
    }

    #[test]
    fn small_header_gives_multiples_of_eight() {
        let bytes = codestream(|b| {
            b.put(1, 1);
            b.put(7, 5);
            b.put(0, 3);
            b.put(3, 5);
        });
        assert_eq!(header_size(&bytes), Some((32, 64)));
    }

    #[test]
    fn large_header_and_aspect_ratio() {
        let bytes = codestream(|b| {
            b.put(0, 1);
            b.put(1, 2);
            b.put(999, 13);
            b.put(7, 3);
        });
        assert_eq!(header_size(&bytes), Some((2000, 1000)));
    }

    #[test]
    fn huge_dimensions_are_reported_not_allocated() {
        let bytes = codestream(|b| {
            b.put(0, 1);
            b.put(3, 2);
            b.put((1 << 30) - 1, 30);
            b.put(0, 3);
            b.put(3, 2);
            b.put((1 << 30) - 1, 30);
        });
        assert_eq!(header_size(&bytes), Some((1 << 30, 1 << 30)));
    }

    #[test]
    fn truncated_header_is_none() {
        assert_eq!(header_size(&[0xFF, 0x0A, 0x00]), None);
        assert_eq!(header_size(&[0x00; 4]), None);
    }

    #[test]
    fn container_with_jxlc_box_is_unwrapped() {
        let inner = codestream(|b| {
            b.put(1, 1);
            b.put(7, 5);
            b.put(0, 3);
            b.put(3, 5);
        });
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&12u32.to_be_bytes());
        bytes.extend_from_slice(b"JXL \r\n\x87\n");
        bytes.extend_from_slice(&((8 + inner.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(b"jxlc");
        bytes.extend(inner);
        assert_eq!(header_size(&bytes), Some((32, 64)));
    }
}
