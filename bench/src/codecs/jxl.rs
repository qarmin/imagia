#![cfg_attr(not(feature = "c-reference"), allow(dead_code, unused_imports))]

use std::io::Cursor;

#[cfg(feature = "c-reference")]
use jpegxl_rs::encode::{ColorEncoding, EncoderFrame, EncoderSpeed, ImageInfo};

use super::{
    Decoder, Encoder, Format, Lang, Library, gray,
    imagia::{ImagiaDecoder, ImagiaEncoder, eight_or_sixteen},
};
use crate::{
    error::{BenchError, Result, ensure},
    image::{Image, Shape},
};

pub const TS: &str = "1.2.840.10008.1.2.4.110";

const LIBJXL: Library = Library {
    name: "libjxl",
    version: "0.13.0 (jpegxl-rs vendored)",
    lang: Lang::Cpp,
    safe: false,
};
const JXL_ENCODER: Library = Library {
    name: "jxl-encoder",
    version: "0.3.4",
    lang: Lang::Rust,
    safe: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Impl {
    Libjxl(u8),
    JxlEncoder(u8),
}

const BACKEND: &str = "imagia (zune-jpegxl / jxl-oxide)";

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = vec![Box::new(ImagiaEncoder {
        name: "imagia jxl".into(),
        how: imagia::Encode::Jxl,
        format: Format::JpegXl,
        ts: TS,
        backend: BACKEND,
        supports: eight_or_sixteen,
    })];
    #[cfg(feature = "c-reference")]
    for effort in [1, 3, 7, 9] {
        all.push(Box::new(Jxl {
            imp: Impl::Libjxl(effort),
        }));
    }
    for effort in [1, 3, 7, 9] {
        all.push(Box::new(Jxl {
            imp: Impl::JxlEncoder(effort),
        }));
    }
    all
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = vec![Box::new(ImagiaDecoder {
        format: Format::JpegXl,
        backend: BACKEND,
    })];
    #[cfg(feature = "c-reference")]
    all.push(Box::new(LibjxlDecoder));
    all
}

struct Jxl {
    imp: Impl,
}

#[cfg(feature = "c-reference")]
fn speed(effort: u8) -> EncoderSpeed {
    match effort {
        1 => EncoderSpeed::Lightning,
        2 => EncoderSpeed::Thunder,
        3 => EncoderSpeed::Falcon,
        4 => EncoderSpeed::Cheetah,
        5 => EncoderSpeed::Hare,
        6 => EncoderSpeed::Wombat,
        7 => EncoderSpeed::Squirrel,
        8 => EncoderSpeed::Kitten,
        9 => EncoderSpeed::Tortoise,
        _ => EncoderSpeed::Glacier,
    }
}

impl Encoder for Jxl {
    fn name(&self) -> String {
        match self.imp {
            Impl::Libjxl(e) => format!("libjxl e{e}"),
            Impl::JxlEncoder(e) => format!("jxl-encoder e{e}"),
        }
    }
    fn format(&self) -> Format {
        Format::JpegXl
    }
    fn transfer_syntax(&self) -> &'static str {
        TS
    }
    fn library(&self) -> Library {
        match self.imp {
            Impl::Libjxl(_) => LIBJXL,
            Impl::JxlEncoder(_) => JXL_ENCODER,
        }
    }
    fn supports(&self, shape: Shape) -> bool {
        shape.bits >= 2
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        let s = image.shape;
        let (w, h) = (u32::from(s.width), u32::from(s.height));
        match self.imp {
            #[cfg(not(feature = "c-reference"))]
            Impl::Libjxl(_) => unreachable!("libjxl needs the c-reference feature"),
            #[cfg(feature = "c-reference")]
            Impl::Libjxl(effort) => {
                let mut enc = jpegxl_rs::encoder_builder()
                    .lossless(true)
                    .speed(speed(effort))
                    .uses_original_profile(true)
                    .color_encoding(if gray(s) {
                        ColorEncoding::SrgbLuma
                    } else {
                        ColorEncoding::Srgb
                    })
                    .build()?;
                let info = ImageInfo::builder()
                    .width(w)
                    .height(h)
                    .bits_per_sample(u32::from(s.bits))
                    .build();
                let mut session = enc.session(&info)?;
                let channels = s.components() as u32;
                if s.bits <= 8 {
                    let data = image.u8_samples();
                    session.add_frame(&EncoderFrame::new(&data).num_channels(channels).bit_depth_from_image())?;
                } else {
                    session.add_frame(
                        &EncoderFrame::new(&image.samples)
                            .num_channels(channels)
                            .bit_depth_from_image(),
                    )?;
                }
                Ok(session.finish()?)
            }
            Impl::JxlEncoder(effort) => {
                use jxl_encoder::{LosslessConfig, PixelLayout};
                let config = LosslessConfig::new().with_effort(effort).with_threads(1);
                let (layout, bytes) = match (gray(s), s.bits <= 8) {
                    (true, true) => (PixelLayout::Gray8, image.u8_samples()),
                    (false, true) => (PixelLayout::Rgb8, image.u8_samples()),
                    (true, false) => (
                        PixelLayout::Gray16,
                        image.samples.iter().flat_map(|v| v.to_ne_bytes()).collect(),
                    ),
                    (false, false) => (
                        PixelLayout::Rgb16,
                        image.samples.iter().flat_map(|v| v.to_ne_bytes()).collect(),
                    ),
                };
                config
                    .encode(&bytes, w, h, layout)
                    .map_err(|e| BenchError::codec_debug("jxl-encoder", &e))
            }
        }
    }
}

/// Decoders hand back 8-bit or full-range 16-bit samples; the stream's own bit depth says how to map
/// them back. A 16-bit stream (zune-jpegxl, jxl-encoder) holds the original values unscaled.
fn rescale(values: impl Iterator<Item = u32>, from_full: u32, stream_bits: u32, shape: Shape) -> Result<Image> {
    let target_max = u32::from(shape.max_value());
    let samples: Vec<u16> = if stream_bits == u32::from(shape.bits) && from_full != target_max {
        values
            .map(|v| ((v * target_max + from_full / 2) / from_full) as u16)
            .collect()
    } else {
        values.map(|v| v as u16).collect()
    };
    Image::new(shape, samples)
}

#[cfg(feature = "c-reference")]
struct LibjxlDecoder;

#[cfg(feature = "c-reference")]
impl Decoder for LibjxlDecoder {
    fn name(&self) -> String {
        "libjxl".into()
    }
    fn format(&self) -> Format {
        Format::JpegXl
    }
    fn library(&self) -> Library {
        LIBJXL
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let dec = jpegxl_rs::decoder_builder().build()?;
        let (meta, pixels) = dec.decode_with::<u16>(stream)?;
        ensure!(
            meta.width == u32::from(shape.width) && meta.height == u32::from(shape.height),
            "dimensions"
        );
        ensure!(
            meta.num_color_channels as usize == shape.components(),
            "{} channels",
            meta.num_color_channels
        );
        let bits = stream_bits(stream)?;
        rescale(pixels.into_iter().map(u32::from), 65535, bits, shape)
    }
}

fn stream_bits(stream: &[u8]) -> Result<u32> {
    let image = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(stream))
        .map_err(|e| BenchError::codec("jxl-oxide", &e))?;
    Ok(image.image_header().metadata.bit_depth.bits_per_sample())
}
