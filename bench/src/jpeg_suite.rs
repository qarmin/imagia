//! Lossy JPEG: full and DCT-scaled decoding, encoding and data-hub's thumbnail, for imagia and the
//! alternatives, on JPEG files as they come and on variants (subsampling, progressive, restarts, quality)
//! encoded from the corpus images.

use std::{fmt::Write as _, time::Instant};

use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image as FirImage};
use imagia::{ColorType, Image as FImage, Scale};
use serde::Serialize;

use crate::{
    alloc::peak_during,
    error::{BenchError, Result, bail},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Op {
    Decode,
    DecodeHalf,
    DecodeQuarter,
    DecodeEighth,
    Encode,
    Thumbnail,
}

impl Op {
    const ALL: [Self; 6] = [
        Self::Decode,
        Self::DecodeHalf,
        Self::DecodeQuarter,
        Self::DecodeEighth,
        Self::Encode,
        Self::Thumbnail,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Decode => "dekodowanie 1/1",
            Self::DecodeHalf => "dekodowanie 1/2",
            Self::DecodeQuarter => "dekodowanie 1/4",
            Self::DecodeEighth => "dekodowanie 1/8",
            Self::Encode => "kodowanie q90 4:2:0",
            Self::Thumbnail => "miniatura 512 q90",
        }
    }

    fn scale(self) -> Option<Scale> {
        match self {
            Self::Decode => Some(Scale::Full),
            Self::DecodeHalf => Some(Scale::Half),
            Self::DecodeQuarter => Some(Scale::Quarter),
            Self::DecodeEighth => Some(Scale::Eighth),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Imp {
    /// imagia: its own decoder (DCT-scaled) and encoder, `thumbnail()`.
    Imagia,
    /// jpeg-decoder (with its own scaled IDCT), jpeg-encoder.
    JpegDecoder,
    /// Full decode by imagia, then fast_image_resize bilinear to the scaled size.
    FullThenResize,
    /// image-rs 0.25 (zune-jpeg 0.5.15 from crates.io) and its JPEG encoder: data-hub without `fastjpeg`.
    ImageRs,
    /// zenjpeg 0.8 (imazen, pure Rust encoder and decoder).
    Zenjpeg,
    /// mozjpeg-rs 0.9 `Encoder::fastest()` (no trellis, libjpeg-turbo-like output).
    MozjpegFast,
    /// mozjpeg-rs 0.9 `Preset::BaselineBalanced`: trellis quantisation + optimised Huffman, baseline.
    Mozjpeg,
    /// libjpeg-turbo (data-hub with `fastjpeg`).
    #[cfg(feature = "c-reference")]
    Turbo,
}

impl Imp {
    fn label(self) -> &'static str {
        match self {
            Self::Imagia => "imagia",
            Self::JpegDecoder => "jpeg-decoder",
            Self::FullThenResize => "imagia 1/1 + resize",
            Self::ImageRs => "image-rs (+fir)",
            Self::Zenjpeg => "zenjpeg",
            Self::MozjpegFast => "mozjpeg-rs fastest",
            Self::Mozjpeg => "mozjpeg-rs trellis",
            #[cfg(feature = "c-reference")]
            Self::Turbo => "libjpeg-turbo (C)",
        }
    }

    fn is_c(self) -> bool {
        #[cfg(feature = "c-reference")]
        if self == Self::Turbo {
            return true;
        }
        false
    }

    fn for_op(op: Op) -> Vec<Self> {
        let mut v = match op {
            Op::Decode => vec![Self::Imagia, Self::JpegDecoder, Self::ImageRs, Self::Zenjpeg],
            Op::DecodeHalf | Op::DecodeQuarter | Op::DecodeEighth => {
                vec![Self::Imagia, Self::JpegDecoder, Self::FullThenResize]
            }
            Op::Encode => vec![
                Self::Imagia,
                Self::ImageRs,
                Self::Zenjpeg,
                Self::MozjpegFast,
                Self::Mozjpeg,
            ],
            Op::Thumbnail => vec![Self::Imagia, Self::JpegDecoder, Self::ImageRs],
        };
        #[cfg(feature = "c-reference")]
        v.push(Self::Turbo);
        v
    }
}

/// 8-bit gray or RGB pixels.
#[derive(Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub data: Vec<u8>,
}

impl Pixels {
    pub fn from_imagia(img: &FImage) -> Result<Self> {
        Self::from_owned(img.clone())
    }

    /// Takes the samples over without copying when the image is already 8-bit gray or RGB.
    fn from_owned(img: FImage) -> Result<Self> {
        let img = if img.bits() > 8 {
            imagia::ops::window(&img, imagia::ops::auto_window(&img))
        } else {
            img
        };
        let img = match img.color() {
            ColorType::GrayAlpha => img.to_color(ColorType::Gray),
            ColorType::Rgba => img.to_color(ColorType::Rgb),
            _ => img,
        };
        let (width, height, channels) = (img.width(), img.height(), img.channels());
        if let imagia::Pixels::U8(data) = img.into_pixels() {
            return Ok(Self {
                width,
                height,
                channels,
                data,
            });
        }
        bail!("not 8-bit")
    }

    #[allow(dead_code)]
    fn from_imagia_copy(img: &FImage) -> Result<Self> {
        let img = img.clone();
        Ok(Self {
            width: img.width(),
            height: img.height(),
            channels: img.channels(),
            data: img.as_u8().ok_or(BenchError::Missing("8-bit"))?.to_vec(),
        })
    }

    fn rgb(&self) -> Vec<u8> {
        if self.channels == 3 {
            self.data.clone()
        } else {
            self.data.iter().flat_map(|&v| [v, v, v]).collect()
        }
    }
}

enum Output {
    Pixels(Pixels),
    Jpeg(Vec<u8>),
}

fn scaled_size(w: u32, h: u32, scale: Scale) -> (u32, u32) {
    (w.div_ceil(scale.factor()), h.div_ceil(scale.factor()))
}

fn resize(p: &Pixels, w: u32, h: u32, filter: FilterType) -> Result<Pixels> {
    let pt = if p.channels == 1 {
        PixelType::U8
    } else {
        PixelType::U8x3
    };
    let src = FirImage::from_vec_u8(p.width, p.height, p.data.clone(), pt)?;
    let mut dst = FirImage::new(w, h, pt);
    Resizer::new().resize(
        &src,
        &mut dst,
        &ResizeOptions::new().resize_alg(ResizeAlg::Convolution(filter)),
    )?;
    Ok(Pixels {
        width: w,
        height: h,
        channels: p.channels,
        data: dst.into_vec(),
    })
}

fn jpeg_decoder(input: &[u8], scale: Scale) -> Result<Pixels> {
    let mut d = jpeg_decoder::Decoder::new(input);
    d.read_info()?;
    let info = d.info().ok_or(BenchError::Missing("no info"))?;
    let (w, h) = scaled_size(u32::from(info.width), u32::from(info.height), scale);
    if scale != Scale::Full {
        d.scale(u16::try_from(w)?, u16::try_from(h)?)?;
    }
    let data = d.decode()?;
    let info = d.info().ok_or(BenchError::Missing("no info"))?;
    let channels = match info.pixel_format {
        jpeg_decoder::PixelFormat::L8 => 1,
        jpeg_decoder::PixelFormat::RGB24 => 3,
        other => bail!("{other:?}"),
    };
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    if data.len() != w as usize * h as usize * channels {
        bail!("jpeg-decoder returned {} bytes for {w}x{h}", data.len());
    }
    Ok(Pixels {
        width: w,
        height: h,
        channels,
        data,
    })
}

fn image_rs_decode(input: &[u8]) -> Result<Pixels> {
    let img = image::load_from_memory_with_format(input, image::ImageFormat::Jpeg)?;
    Pixels::from_imagia(&img_to_imagia(img)?)
}

fn img_to_imagia(img: image::DynamicImage) -> Result<FImage> {
    let (w, h) = (img.width(), img.height());
    Ok(match img {
        image::DynamicImage::ImageLuma8(b) => FImage::from_u8(w, h, ColorType::Gray, b.into_raw())?,
        other => FImage::from_u8(w, h, ColorType::Rgb, other.into_rgb8().into_raw())?,
    })
}

fn jpeg_encoder_encode(p: &Pixels) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, 90);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    let color = if p.channels == 1 {
        jpeg_encoder::ColorType::Luma
    } else {
        jpeg_encoder::ColorType::Rgb
    };
    e.encode(&p.data, u16::try_from(p.width)?, u16::try_from(p.height)?, color)?;
    Ok(out)
}

fn image_rs_encode(p: &Pixels) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    let color = if p.channels == 1 {
        image::ExtendedColorType::L8
    } else {
        image::ExtendedColorType::Rgb8
    };
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).write_image(&p.data, p.width, p.height, color)?;
    Ok(out)
}

fn zenjpeg_decode(input: &[u8]) -> Result<Pixels> {
    let result = zenjpeg::decoder::Decoder::new()
        .decode(input, enough::Unstoppable)
        .map_err(|e| BenchError::codec_debug("zenjpeg", &e))?;
    let (width, height) = result.dimensions();
    let data = result
        .pixels_u8()
        .ok_or(BenchError::Missing("zenjpeg: not u8"))?
        .to_vec();
    let channels = data.len() / (width as usize * height as usize);
    if channels != 1 && channels != 3 {
        bail!("zenjpeg: {channels} channels");
    }
    Ok(Pixels {
        width,
        height,
        channels,
        data,
    })
}

fn zenjpeg_encode(p: &Pixels) -> Result<Vec<u8>> {
    use zenjpeg::encoder::{ChromaSubsampling, EncoderConfig, PixelLayout};
    let (config, layout) = if p.channels == 1 {
        (EncoderConfig::grayscale(90), PixelLayout::Gray8Srgb)
    } else {
        (
            EncoderConfig::ycbcr(90, ChromaSubsampling::Quarter),
            PixelLayout::Rgb8Srgb,
        )
    };
    let mut enc = config
        .encode_from_bytes(p.width, p.height, layout)
        .map_err(|e| BenchError::codec_debug("zenjpeg", &e))?;
    enc.push_packed(&p.data, enough::Unstoppable)
        .map_err(|e| BenchError::codec_debug("zenjpeg", &e))?;
    enc.finish().map_err(|e| BenchError::codec_debug("zenjpeg", &e))
}

fn mozjpeg_encode(p: &Pixels, fastest: bool) -> Result<Vec<u8>> {
    let encoder = if fastest {
        mozjpeg_rs::Encoder::fastest()
    } else {
        mozjpeg_rs::Encoder::new(mozjpeg_rs::Preset::BaselineBalanced)
    };
    let encoder = encoder.quality(90).subsampling(mozjpeg_rs::Subsampling::S420);
    let out = if p.channels == 1 {
        encoder.encode_gray(&p.data, p.width, p.height)
    } else {
        encoder.encode_rgb(&p.data, p.width, p.height)
    };
    out.map_err(|e| BenchError::codec_debug("mozjpeg-rs", &e))
}

/// data-hub without `fastjpeg`: full decode, resize so the shorter side ratio reaches 512, encode q90.
fn image_rs_thumbnail(input: &[u8]) -> Result<Vec<u8>> {
    let p = image_rs_decode(input)?;
    let scale = (512.0 / f64::from(p.width)).max(512.0 / f64::from(p.height));
    if scale >= 1.0 {
        return image_rs_encode(&p);
    }
    let (w, h) = (
        (f64::from(p.width) * scale).ceil() as u32,
        (f64::from(p.height) * scale).ceil() as u32,
    );
    image_rs_encode(&resize(&p, w, h, FilterType::Lanczos3)?)
}

fn jpeg_decoder_thumbnail(input: &[u8]) -> Result<Vec<u8>> {
    let info = imagia::info(input)?;
    let scale = Scale::largest_keeping(info.width, info.height, 512);
    jpeg_encoder_encode(&jpeg_decoder(input, scale)?)
}

#[cfg(feature = "c-reference")]
mod turbo {
    use imagia::Scale;
    use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor, Subsamp};

    use super::Pixels;
    use crate::error::{BenchError, Result};

    pub fn decode(input: &[u8], scale: Scale) -> Result<Pixels> {
        let mut d = Decompressor::new()?;
        let header = d.read_header(input)?;
        let factor = ScalingFactor::new(1, scale.factor() as usize);
        d.set_scaling_factor(factor)?;
        let s = header.scaled(factor);
        let gray = header.subsamp == Subsamp::Gray;
        let channels = if gray { 1 } else { 3 };
        let mut data = vec![0_u8; s.width * s.height * channels];
        let format = if gray { PixelFormat::GRAY } else { PixelFormat::RGB };
        d.decompress(
            input,
            Image {
                pixels: data.as_mut_slice(),
                width: s.width,
                pitch: s.width * channels,
                height: s.height,
                format,
            },
        )?;
        Ok(Pixels {
            width: s.width as u32,
            height: s.height as u32,
            channels,
            data,
        })
    }

    pub fn encode(p: &Pixels) -> Result<Vec<u8>> {
        encode_with(
            p,
            90,
            if p.channels == 1 {
                Subsamp::Gray
            } else {
                Subsamp::Sub2x2
            },
        )
    }

    pub fn encode_with(p: &Pixels, quality: i32, subsamp: Subsamp) -> Result<Vec<u8>> {
        encode_progressive(p, quality, subsamp, false)
    }

    /// `progressive`: libjpeg's `jpeg_simple_progression` script (spectral selection + successive approximation).
    pub fn encode_progressive(p: &Pixels, quality: i32, subsamp: Subsamp, progressive: bool) -> Result<Vec<u8>> {
        let mut c = turbojpeg::Compressor::new()?;
        c.set_quality(quality)?;
        c.set_subsamp(subsamp)?;
        c.set_progressive(progressive)?;
        let format = if p.channels == 1 {
            PixelFormat::GRAY
        } else {
            PixelFormat::RGB
        };
        let img = Image {
            pixels: p.data.as_slice(),
            width: p.width as usize,
            pitch: p.width as usize * p.channels,
            height: p.height as usize,
            format,
        };
        Ok(c.compress_to_vec(img)?)
    }

    /// data-hub's `resize_jpeg_dct(frame, 512, 512, 90)` with `fastjpeg`.
    pub fn thumbnail(input: &[u8]) -> Result<Vec<u8>> {
        let header = Decompressor::new()?.read_header(input)?;
        let best = Decompressor::supported_scaling_factors()
            .iter()
            .filter(|&&f| {
                let s = header.scaled(f);
                s.width <= header.width && s.height <= header.height && s.width >= 512 && s.height >= 512
            })
            .min_by_key(|&&f| header.scaled(f).width * header.scaled(f).height)
            .copied()
            .ok_or(BenchError::Missing("no scale"))?;
        let s = header.scaled(best);
        let mut pixels = vec![0_u8; s.width * s.height * 3];
        let mut d = Decompressor::new()?;
        d.set_scaling_factor(best)?;
        d.decompress(
            input,
            Image {
                pixels: pixels.as_mut_slice(),
                width: s.width,
                pitch: s.width * 3,
                height: s.height,
                format: PixelFormat::RGB,
            },
        )?;
        let rgb =
            image::RgbImage::from_raw(s.width as u32, s.height as u32, pixels).ok_or(BenchError::Missing("rgb"))?;
        Ok(turbojpeg::compress_image(&rgb, 90, Subsamp::Sub2x2)?.to_vec())
    }
}

/// `[... q90 4:2:0]` inputs re-encoded by libjpeg-turbo as progressive with successive approximation (its default
/// script, what most progressive files out there use; `jpeg-encoder` writes spectral selection only).
#[cfg(feature = "c-reference")]
pub fn turbo_progressive_variants(inputs: &[(String, Vec<u8>)]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for (name, jpeg) in inputs.iter().filter(|(n, _)| n.ends_with(" q90 4:2:0]")) {
        let p = turbo::decode(jpeg, Scale::Full)?;
        let subsamp = if p.channels == 1 {
            turbojpeg::Subsamp::Gray
        } else {
            turbojpeg::Subsamp::Sub2x2
        };
        let bytes = turbo::encode_progressive(&p, 90, subsamp, true)?;
        out.push((name.replace(" q90 4:2:0]", " q90 4:2:0 progresywny SA]"), bytes));
    }
    Ok(out)
}

/// Re-encodes of the `[plik]`/`q90 4:2:0` inputs in layouts the suite's variants lack: libjpeg-turbo progressive
/// (successive approximation, which `jpeg-encoder` does not write) in every subsampling, `jpeg-encoder` sequential
/// with one scan per component (optimised tables) and progressive with restart markers.
#[cfg(feature = "c-reference")]
pub fn identity_extra_inputs(inputs: &[(String, Vec<u8>)]) -> Result<Vec<(String, Vec<u8>)>> {
    use turbojpeg::Subsamp;
    let mut out = Vec::new();
    for (name, jpeg) in inputs.iter().filter(|(n, _)| n.ends_with("4:2:0]")) {
        let p = turbo::decode(jpeg, Scale::Full)?;
        let modes: &[(&str, Subsamp)] = if p.channels == 1 {
            &[("gray", Subsamp::Gray)]
        } else {
            &[
                ("4:2:0", Subsamp::Sub2x2),
                ("4:2:2", Subsamp::Sub2x1),
                ("4:4:4", Subsamp::None),
            ]
        };
        for &(label, subsamp) in modes {
            for q in [75, 95] {
                let bytes = turbo::encode_progressive(&p, q, subsamp, true)?;
                out.push((format!("{name} -> turbo progresywny q{q} {label}"), bytes));
            }
        }
        let color = if p.channels == 1 {
            jpeg_encoder::ColorType::Luma
        } else {
            jpeg_encoder::ColorType::Rgb
        };
        for (label, progressive, restart) in [("skan na komponent", false, 0), ("progresywny restart 3", true, 3)] {
            let mut bytes = Vec::new();
            let mut e = jpeg_encoder::Encoder::new(&mut bytes, 90);
            e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
            e.set_optimized_huffman_tables(!progressive);
            e.set_progressive(progressive);
            e.set_restart_interval(restart);
            e.encode(&p.data, u16::try_from(p.width)?, u16::try_from(p.height)?, color)?;
            out.push((format!("{name} -> jpeg-encoder {label}"), bytes));
        }
    }
    Ok(out)
}

/// imagia's JPEG decoder against libjpeg-turbo, pixel for pixel, at every scale; also counts the inputs the
/// own decoder rejects (they go to the zune-jpeg fallback).
#[cfg(feature = "c-reference")]
pub fn decoder_identity(inputs: &[(String, Vec<u8>)]) -> Result<String> {
    let mut out = String::new();
    let (mut same, mut total, mut fallback) = (0, 0, 0);
    for (name, jpeg) in inputs {
        if let Err(e) = imagia::decode_jpeg_without_fallback(jpeg, Scale::Full) {
            fallback += 1;
            out.push_str(&format!("FALLBACK {name}: {e}\n"));
        }
        for scale in [Scale::Full, Scale::Half, Scale::Quarter, Scale::Eighth] {
            let ours = Pixels::from_imagia(&imagia::decode_scaled(jpeg, scale)?)?;
            let theirs = turbo::decode(jpeg, scale)?;
            total += 1;
            if (ours.width, ours.height, ours.channels) == (theirs.width, theirs.height, theirs.channels)
                && ours.data == theirs.data
            {
                same += 1;
            } else {
                let diff = ours.data.iter().zip(&theirs.data).filter(|(a, b)| a != b).count();
                let max = ours
                    .data
                    .iter()
                    .zip(&theirs.data)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap_or(0);
                out.push_str(&format!(
                    "DIFFER {name} {scale:?}: {}x{}x{} vs {}x{}x{}, {diff} samples differ, max {max}\n",
                    ours.width, ours.height, ours.channels, theirs.width, theirs.height, theirs.channels
                ));
            }
        }
    }
    out.push_str(&format!(
        "imagia JPEG decoder: {same}/{total} decodes pixel-identical to libjpeg-turbo, {fallback}/{} inputs \
         through the zune-jpeg fallback\n",
        inputs.len()
    ));
    Ok(out)
}

/// `input` re-encoded by libjpeg-turbo (4:2:0 or gray), progressive or sequential.
#[cfg(feature = "c-reference")]
pub fn reencode(input: &[u8], quality: i32, progressive: bool) -> Result<Vec<u8>> {
    let p = turbo::decode(input, Scale::Full)?;
    let subsamp = if p.channels == 1 {
        turbojpeg::Subsamp::Gray
    } else {
        turbojpeg::Subsamp::Sub2x2
    };
    turbo::encode_progressive(&p, quality, subsamp, progressive)
}

/// libjpeg-turbo's version of a `prof` operation; returns a size to keep the work alive.
#[cfg(feature = "c-reference")]
pub fn turbo_op(op: &str, bytes: &[u8], decoded: &Pixels) -> Result<usize> {
    Ok(match op {
        "decode" => turbo::decode(bytes, Scale::Full)?.data.len(),
        "half" => turbo::decode(bytes, Scale::Half)?.data.len(),
        "quarter" => turbo::decode(bytes, Scale::Quarter)?.data.len(),
        "eighth" => turbo::decode(bytes, Scale::Eighth)?.data.len(),
        "encode" | "encode-half" => turbo::encode(decoded)?.len(),
        "thumb" => turbo::thumbnail(bytes)?.len(),
        other => {
            return Err(BenchError::Unknown {
                kind: "op",
                name: other.to_string(),
            });
        }
    })
}

/// imagia's JPEG encoder against libjpeg-turbo, byte for byte, over qualities and subsamplings.
#[cfg(feature = "c-reference")]
pub fn encoder_identity(sources: &[(String, FImage)]) -> Result<String> {
    use turbojpeg::Subsamp;
    let mut out = String::new();
    let (mut same, mut total) = (0, 0);
    let mut cases = Vec::new();
    for (name, image) in sources {
        let p = Pixels::from_imagia(image)?;
        // Odd crops exercise the edge replication and the dummy blocks of partial MCUs.
        for (w, h) in [
            (p.width, p.height),
            (p.width - 7, p.height - 5),
            (p.width.min(37), p.height.min(13)),
        ] {
            let row = p.width as usize * p.channels;
            let data = (0..h as usize)
                .flat_map(|y| &p.data[y * row..y * row + w as usize * p.channels])
                .copied()
                .collect();
            cases.push((
                format!("{name} {w}x{h}"),
                Pixels {
                    width: w,
                    height: h,
                    channels: p.channels,
                    data,
                },
            ));
        }
    }
    for (name, p) in &cases {
        let color = if p.channels == 1 {
            ColorType::Gray
        } else {
            ColorType::Rgb
        };
        let img = FImage::from_u8(p.width, p.height, color, p.data.clone())?;
        let modes: &[(imagia::Subsampling, Subsamp)] = if p.channels == 1 {
            &[(imagia::Subsampling::S420, Subsamp::Gray)]
        } else {
            &[
                (imagia::Subsampling::S420, Subsamp::Sub2x2),
                (imagia::Subsampling::S422, Subsamp::Sub2x1),
                (imagia::Subsampling::S444, Subsamp::None),
            ]
        };
        for &(ours, theirs) in modes {
            for q in [50_u8, 75, 90, 95, 100] {
                let a = img.encode(&imagia::Encode::Jpeg {
                    quality: q,
                    subsampling: ours,
                })?;
                let b = turbo::encode_with(p, i32::from(q), theirs)?;
                total += 1;
                if a == b {
                    same += 1;
                } else {
                    let first = a
                        .iter()
                        .zip(&b)
                        .position(|(x, y)| x != y)
                        .unwrap_or(a.len().min(b.len()));
                    out.push_str(&format!(
                        "DIFFER {name} {ours:?} q{q}: {} vs {} bytes, first difference at {first}\n",
                        a.len(),
                        b.len()
                    ));
                }
            }
        }
    }
    out.push_str(&format!(
        "imagia JPEG encoder: {same}/{total} outputs byte-identical to libjpeg-turbo\n"
    ));
    Ok(out)
}

fn run(op: Op, imp: Imp, input: &[u8], decoded: &Pixels, decoded_image: &FImage) -> Result<Output> {
    if let Some(scale) = op.scale() {
        return Ok(Output::Pixels(match imp {
            Imp::Imagia => Pixels::from_owned(imagia::decode_scaled(input, scale)?)?,
            Imp::JpegDecoder => jpeg_decoder(input, scale)?,
            Imp::FullThenResize => {
                let full = Pixels::from_owned(imagia::decode(input)?)?;
                let (w, h) = scaled_size(full.width, full.height, scale);
                resize(&full, w, h, FilterType::Bilinear)?
            }
            Imp::ImageRs => image_rs_decode(input)?,
            Imp::Zenjpeg => zenjpeg_decode(input)?,
            #[cfg(feature = "c-reference")]
            Imp::Turbo => turbo::decode(input, scale)?,
            other => bail!("{other:?} does not decode"),
        }));
    }
    Ok(Output::Jpeg(match (op, imp) {
        (Op::Encode, Imp::Imagia) => decoded_image.to_jpeg(90)?,
        (Op::Encode, Imp::ImageRs) => image_rs_encode(decoded)?,
        (Op::Encode, Imp::Zenjpeg) => zenjpeg_encode(decoded)?,
        (Op::Encode, Imp::MozjpegFast) => mozjpeg_encode(decoded, true)?,
        (Op::Encode, Imp::Mozjpeg) => mozjpeg_encode(decoded, false)?,
        (Op::Thumbnail, Imp::Imagia) => imagia::thumbnail(input, 512, 90)?,
        (Op::Thumbnail, Imp::JpegDecoder) => jpeg_decoder_thumbnail(input)?,
        (Op::Thumbnail, Imp::ImageRs) => image_rs_thumbnail(input)?,
        #[cfg(feature = "c-reference")]
        (Op::Encode, Imp::Turbo) => turbo::encode(decoded)?,
        #[cfg(feature = "c-reference")]
        (Op::Thumbnail, Imp::Turbo) => turbo::thumbnail(input)?,
        _ => bail!("{op:?} with {imp:?}"),
    }))
}

fn psnr(a: &Pixels, b: &Pixels) -> Option<f64> {
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    let (ra, rb) = (a.rgb(), b.rgb());
    let mse = ra
        .iter()
        .zip(&rb)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / ra.len() as f64;
    Some(if mse == 0.0 {
        99.0
    } else {
        10.0 * (65025.0 / mse).log10()
    })
}

/// On the central crop of at most `SSIM_CROP` x `SSIM_CROP`: the metric costs seconds on a 10 MP image.
const SSIM_CROP: u32 = 768;

fn ssimulacra2(a: &Pixels, b: &Pixels) -> Option<f64> {
    use ssimulacra2::{ColorPrimaries, Rgb, TransferCharacteristic, compute_frame_ssimulacra2};
    if (a.width, a.height) != (b.width, b.height) || a.width < 8 || a.height < 8 {
        return None;
    }
    let (cw, ch) = (a.width.min(SSIM_CROP), a.height.min(SSIM_CROP));
    let (x0, y0) = ((a.width - cw) / 2, (a.height - ch) / 2);
    let frame = |p: &Pixels| {
        let rgb = p.rgb();
        let mut data = Vec::with_capacity(cw as usize * ch as usize);
        for y in y0..y0 + ch {
            for x in x0..x0 + cw {
                let i = (y as usize * p.width as usize + x as usize) * 3;
                data.push([
                    f32::from(rgb[i]) / 255.0,
                    f32::from(rgb[i + 1]) / 255.0,
                    f32::from(rgb[i + 2]) / 255.0,
                ]);
            }
        }
        Rgb::new(
            data,
            cw as usize,
            ch as usize,
            TransferCharacteristic::SRGB,
            ColorPrimaries::BT709,
        )
        .ok()
    };
    compute_frame_ssimulacra2(frame(a)?, frame(b)?).ok()
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub input: String,
    pub op: Op,
    pub implementation: Imp,
    pub lang: &'static str,
    pub width: u32,
    pub height: u32,
    pub ms: Option<f64>,
    pub peak_mb: Option<f64>,
    pub bytes: Option<usize>,
    pub psnr: Option<f64>,
    pub ssimulacra2: Option<f64>,
    pub error: Option<String>,
}

/// The JPEG inputs: files as they are plus variants encoded from 8-bit renditions of the corpus images.
pub fn inputs(sources: &[(String, FImage, Option<Vec<u8>>)]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for (name, image, original) in sources {
        if let Some(jpeg) = original {
            out.push((format!("{name} [plik]"), jpeg.clone()));
        }
        let p = Pixels::from_imagia(image)?;
        let color = if p.channels == 1 {
            jpeg_encoder::ColorType::Luma
        } else {
            jpeg_encoder::ColorType::Rgb
        };
        let variants: &[(&str, u8, jpeg_encoder::SamplingFactor, bool, u16)] = &[
            ("q90 4:2:0", 90, jpeg_encoder::SamplingFactor::F_2_2, false, 0),
            ("q90 4:4:4", 90, jpeg_encoder::SamplingFactor::F_1_1, false, 0),
            ("q90 4:2:2", 90, jpeg_encoder::SamplingFactor::F_2_1, false, 0),
            ("q75 4:2:0", 75, jpeg_encoder::SamplingFactor::F_2_2, false, 0),
            (
                "q90 4:2:0 progresywny",
                90,
                jpeg_encoder::SamplingFactor::F_2_2,
                true,
                0,
            ),
            ("q90 4:2:0 restart 4", 90, jpeg_encoder::SamplingFactor::F_2_2, false, 4),
        ];
        for &(label, q, sampling, progressive, restart) in variants {
            if p.channels == 1 && label != "q90 4:2:0" && label != "q90 4:2:0 progresywny" {
                continue;
            }
            let mut jpeg = Vec::new();
            let mut e = jpeg_encoder::Encoder::new(&mut jpeg, q);
            e.set_sampling_factor(sampling);
            e.set_progressive(progressive);
            if restart > 0 {
                e.set_restart_interval(restart);
            }
            e.encode(&p.data, u16::try_from(p.width)?, u16::try_from(p.height)?, color)?;
            let kind = if p.channels == 1 { "gray" } else { "rgb" };
            out.push((format!("{name} [{kind} {label}]"), jpeg));
        }
    }
    Ok(out)
}

pub fn bench(inputs: &[(String, Vec<u8>)], runs: usize, max_seconds: f64) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    let mut too_slow: std::collections::HashMap<(Op, Imp), f64> = std::collections::HashMap::new();
    for (name, input) in inputs {
        let reference =
            jpeg_decoder(input, Scale::Full).map_err(BenchError::context(format!("reference decode of {name}")))?;
        let reference_image = FImage::from_u8(
            reference.width,
            reference.height,
            if reference.channels == 1 {
                ColorType::Gray
            } else {
                ColorType::Rgb
            },
            reference.data.clone(),
        )?;
        let pixels = reference.width as f64 * reference.height as f64;
        for op in Op::ALL {
            for imp in Imp::for_op(op) {
                let base = Row {
                    input: name.clone(),
                    op,
                    implementation: imp,
                    lang: if imp.is_c() { "C" } else { "Rust" },
                    width: reference.width,
                    height: reference.height,
                    ms: None,
                    peak_mb: None,
                    bytes: None,
                    psnr: None,
                    ssimulacra2: None,
                    error: None,
                };
                if let Some(rate) = too_slow.get(&(op, imp)).filter(|&&rate| rate * pixels > max_seconds) {
                    rows.push(Row {
                        error: Some(format!("TOO SLOW: ~{:.0} s predicted", rate * pixels)),
                        ..base
                    });
                    continue;
                }
                let mut best = f64::MAX;
                let mut peak = 0;
                let mut result = Err(BenchError::Missing("not run"));
                for _ in 0..runs.max(1) {
                    let start = Instant::now();
                    let (r, p) = peak_during(|| {
                        std::panic::catch_unwind(|| run(op, imp, input, &reference, &reference_image))
                            .unwrap_or_else(|_| Err(BenchError::Panic(String::new())))
                    });
                    let t = start.elapsed().as_secs_f64();
                    best = best.min(t);
                    peak = peak.max(p);
                    let failed = r.is_err();
                    result = r;
                    if failed || t > max_seconds {
                        break;
                    }
                }
                let rate = too_slow.entry((op, imp)).or_insert(0.0);
                *rate = rate.max(best / pixels);
                let row = match result {
                    Err(e) => Row {
                        error: Some(format!("{e:#}")),
                        ..base
                    },
                    Ok(out) => {
                        let (bytes, quality_pixels, against) = match out {
                            Output::Pixels(p) => {
                                let target = if op == Op::Decode {
                                    reference.clone()
                                } else {
                                    resize(&reference, p.width, p.height, FilterType::Lanczos3)?
                                };
                                (None, p, target)
                            }
                            Output::Jpeg(jpeg) => {
                                let back = jpeg_decoder(&jpeg, Scale::Full)?;
                                let target = if op == Op::Encode {
                                    reference.clone()
                                } else {
                                    resize(&reference, back.width, back.height, FilterType::Lanczos3)?
                                };
                                (Some(jpeg.len()), back, target)
                            }
                        };
                        Row {
                            width: quality_pixels.width,
                            height: quality_pixels.height,
                            ms: Some(best * 1e3),
                            peak_mb: (!imp.is_c()).then_some(peak as f64 / 1e6),
                            bytes,
                            psnr: psnr(&quality_pixels, &against),
                            ssimulacra2: ssimulacra2(&quality_pixels, &against),
                            ..base
                        }
                    }
                };
                rows.push(row);
            }
        }
        eprintln!("{name}");
    }
    Ok(rows)
}

/// What an input is, from its `[...]` label: the dimension the imagia / libjpeg-turbo ratios are split by.
#[cfg(feature = "c-reference")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputKind {
    File,
    Gray,
    S420,
    S422,
    S444,
    Restart,
    Progressive,
    ProgressiveSa,
}

#[cfg(feature = "c-reference")]
impl InputKind {
    const ALL: [Self; 8] = [
        Self::File,
        Self::Gray,
        Self::S420,
        Self::S422,
        Self::S444,
        Self::Restart,
        Self::Progressive,
        Self::ProgressiveSa,
    ];

    fn of(input: &str) -> Option<Self> {
        let label = input.rsplit_once('[')?.1;
        Some(if label.starts_with("plik") {
            Self::File
        } else if label.contains("progresywny SA") {
            Self::ProgressiveSa
        } else if label.contains("progresywny") {
            Self::Progressive
        } else if label.contains("restart") {
            Self::Restart
        } else if label.starts_with("gray") {
            Self::Gray
        } else if label.contains("4:4:4") {
            Self::S444
        } else if label.contains("4:2:2") {
            Self::S422
        } else {
            Self::S420
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::File => "plik",
            Self::Gray => "gray",
            Self::S420 => "4:2:0",
            Self::S422 => "4:2:2",
            Self::S444 => "4:4:4",
            Self::Restart => "restart",
            Self::Progressive => "progresywny",
            Self::ProgressiveSa => "progresywny SA",
        }
    }
}

/// imagia time / libjpeg-turbo time per operation and kind of input, over the inputs both finished.
#[cfg(feature = "c-reference")]
fn ratios_by_kind(rows: &[Row]) -> String {
    let mut out = String::from(
        "\n## imagia / libjpeg-turbo według rodzaju wejścia (suma czasów, wejścia zmierzone u obu)\n\n| operacja |",
    );
    for kind in InputKind::ALL {
        let _ = write!(out, " {} |", kind.label());
    }
    out.push_str("\n|---|");
    out.push_str(&"---|".repeat(InputKind::ALL.len()));
    out.push('\n');
    let time = |input: &str, op: Op, imp: Imp| {
        rows.iter()
            .find(|r| r.input == input && r.op == op && r.implementation == imp)
            .and_then(|r| r.ms)
    };
    for op in Op::ALL {
        let _ = write!(out, "| {} |", op.label());
        for kind in InputKind::ALL {
            let (mut frey, mut turbo) = (0.0, 0.0);
            for r in rows.iter().filter(|r| r.op == op && r.implementation == Imp::Imagia) {
                if InputKind::of(&r.input) != Some(kind) {
                    continue;
                }
                if let (Some(f), Some(t)) = (r.ms, time(&r.input, op, Imp::Turbo)) {
                    frey += f;
                    turbo += t;
                }
            }
            let cell = if turbo > 0.0 {
                format!("{:.3}", frey / turbo)
            } else {
                "-".into()
            };
            let _ = write!(out, " {cell} |");
        }
        out.push('\n');
    }
    out
}

pub fn markdown(rows: &[Row], header: &str) -> String {
    let mut out = String::from(header);
    out.push_str("\n## Zbiorczo (suma czasów po wszystkich wejściach, średnie jakości)\n\n| operacja | implementacja | język | czas łącznie ms | szczyt pamięci MB (max) | PSNR dB (śr.) | SSIMULACRA2 (śr.) | błędy / za wolne |\n|---|---|---|---|---|---|---|---|\n");
    for op in Op::ALL {
        for imp in Imp::for_op(op) {
            let sel: Vec<&Row> = rows.iter().filter(|r| r.op == op && r.implementation == imp).collect();
            if sel.is_empty() {
                continue;
            }
            let ok: Vec<&&Row> = sel.iter().filter(|r| r.ms.is_some()).collect();
            let total: f64 = ok.iter().filter_map(|r| r.ms).sum();
            let peak = ok
                .iter()
                .filter_map(|r| r.peak_mb)
                .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            let mean = |f: fn(&Row) -> Option<f64>| {
                let v: Vec<f64> = ok.iter().filter_map(|r| f(r)).collect();
                if v.is_empty() {
                    "-".into()
                } else {
                    format!("{:.2}", v.iter().sum::<f64>() / v.len() as f64)
                }
            };
            let bad = sel.len() - ok.len();
            let _ = writeln!(
                out,
                "| {} | {} | {} | {:.1} | {} | {} | {} | {} |",
                op.label(),
                imp.label(),
                if imp.is_c() { "C" } else { "Rust" },
                total,
                peak.map_or("n/d".into(), |p| format!("{p:.1}")),
                mean(|r| r.psnr),
                mean(|r| r.ssimulacra2),
                if bad > 0 {
                    format!("{bad}/{}", sel.len())
                } else {
                    "-".into()
                }
            );
        }
    }
    #[cfg(feature = "c-reference")]
    out.push_str(&ratios_by_kind(rows));
    out.push_str("\n## Wszystkie pomiary\n\n| wejście | operacja | implementacja | wynik | ms | MB | KB | PSNR | SSIMU2 |\n|---|---|---|---|---|---|---|---|---|\n");
    for r in rows {
        let f = |v: Option<f64>, p: usize| v.map_or("-".into(), |v| format!("{v:.p$}"));
        let result = r.error.as_ref().map_or(format!("{}x{}", r.width, r.height), |e| {
            e.chars().take(70).collect::<String>().replace('|', "/")
        });
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            r.input,
            r.op.label(),
            r.implementation.label(),
            result,
            f(r.ms, 1),
            f(r.peak_mb, 1),
            r.bytes.map_or("-".into(), |b| format!("{:.0}", b as f64 / 1024.0)),
            f(r.psnr, 2),
            f(r.ssimulacra2, 2)
        );
    }
    out
}
