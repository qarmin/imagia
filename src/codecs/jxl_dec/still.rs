//! Still images: the first frame of a codestream converted to an `Image`. Only the supported subset (single plain frame: modular without XYB, or VarDCT as sRGB/linear/gamma RGB, without upsampling or cropping) decodes yet.

use super::bitreader::BitReader;
use super::container;
use super::frame::FrameType;
use super::frame_decode::decode_modular_frame;
use super::headers::{ColourEncoding, ImageHeader, colour_space, ec_type, primaries, transfer};
use super::vardct::frame::decode_vardct_frame;
use super::vardct::restoration::{epf, gaborish, xyb_to_linear_rgb};
use super::read_preamble;
use crate::codecs::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jxl";

fn rescale(v: i32, from_max: i64, to_max: i64) -> u16 {
    if from_max == to_max {
        return v.clamp(0, to_max as i32) as u16;
    }
    let v = i64::from(v).clamp(0, from_max);
    ((v * to_max + from_max / 2) / from_max) as u16
}

pub(crate) fn decode_still(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let stream = container::codestream(bytes)?;
    let body = stream.strip_prefix(&[0xFF, 0x0A]).ok_or_else(|| Error::corrupt(CODEC, "missing codestream signature"))?;
    let mut reader = BitReader::new(body);
    let preamble = read_preamble(&mut reader)?;
    let header = &preamble.header;
    let meta = &header.metadata;
    if meta.bit_depth.float_sample || meta.bit_depth.bits_per_sample > 16 {
        return Err(Error::unsupported(CODEC, "float or deep samples"));
    }
    let at = reader.bit_position() / 8;
    if meta.xyb_encoded {
        return decode_xyb_still(body, at, header, options);
    }
    let frame = decode_modular_frame(body, at, header, &options.limits, options.threads)?;
    let fh = &frame.header;
    let plain = fh.frame_type == FrameType::Regular
        && fh.is_last
        && !fh.have_crop
        && fh.upsampling == 1
        && fh.ec_upsampling.iter().all(|&u| u == 1)
        && fh.width == header.size.width
        && fh.height == header.size.height;
    if !plain {
        return Err(Error::unsupported(CODEC, "animation, cropped frames or upsampling"));
    }
    let (width, height) = (header.size.width as usize, header.size.height as usize);
    let colour = header.colour_channels();
    let alpha_index = meta
        .extra_channels
        .iter()
        .position(|e| e.kind == ec_type::ALPHA && e.dim_shift == 0)
        .map(|i| fh.encoded_color_channels + i);
    let bits = meta.bit_depth.bits_per_sample.max(1) as u8;
    let max = (1i64 << bits) - 1;
    let color = match (meta.colour.colour_space == colour_space::GRAY || colour == 1, alpha_index.is_some()) {
        (true, false) => ColorType::Gray,
        (true, true) => ColorType::GrayAlpha,
        (false, false) => ColorType::Rgb,
        (false, true) => ColorType::Rgba,
    };
    let channels = color.channels();
    let mut samples = vec![0u16; width * height * channels];
    for c in 0..colour.min(channels) {
        let plane = &frame.channels[c];
        for (i, &v) in plane.data.iter().enumerate() {
            samples[i * channels + c] = rescale(v, max, max);
        }
    }
    if let Some(index) = alpha_index {
        let alpha_bits = meta.extra_channels[index - fh.encoded_color_channels].bit_depth.bits_per_sample.clamp(1, 31);
        let alpha_max = (1i64 << alpha_bits) - 1;
        let plane = &frame.channels[index];
        for (i, &v) in plane.data.iter().enumerate() {
            samples[i * channels + channels - 1] = rescale(v, alpha_max, max);
        }
    }
    Image::from_samples(header.size.width, header.size.height, bits, color, samples)
}

/// Encodes a linear value with the transfer function of `colour`, or `None` when it is not supported.
fn transfer_encoder(colour: &ColourEncoding) -> Option<Box<dyn Fn(f32) -> f32>> {
    if colour.colour_space != colour_space::RGB || colour.primaries != primaries::SRGB {
        return None;
    }
    if colour.have_gamma {
        let gamma = colour.gamma as f32 / 1e7;
        return Some(Box::new(move |v| v.max(0.0).powf(gamma)));
    }
    match colour.transfer {
        transfer::LINEAR => Some(Box::new(|v| v)),
        transfer::SRGB => Some(Box::new(|v| if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })),
        _ => None,
    }
}

fn decode_xyb_still(body: &[u8], at: usize, header: &ImageHeader, options: &DecodeOptions) -> Result<Image> {
    let meta = &header.metadata;
    let encode = transfer_encoder(&meta.colour).ok_or_else(|| Error::unsupported(CODEC, "colour encodings other than sRGB primaries"))?;
    let mut frame = decode_vardct_frame(body, at, header, &options.limits, options.threads)?;
    let fh = &frame.header;
    let plain = fh.frame_type == FrameType::Regular
        && fh.is_last
        && !fh.have_crop
        && fh.upsampling == 1
        && fh.ec_upsampling.iter().all(|&u| u == 1)
        && fh.jpeg_upsampling == [0; 3]
        && fh.width == header.size.width
        && fh.height == header.size.height;
    if !plain {
        return Err(Error::unsupported(CODEC, "animation, cropped frames, upsampling or subsampled chroma"));
    }
    let (width, height) = (fh.coded_width() as usize, fh.coded_height() as usize);
    if let Some(weights) = &fh.restoration.gaborish {
        gaborish(&mut frame.planes, weights, width, height);
    }
    if let Some(params) = fh.restoration.epf.as_ref().filter(|p| p.iterations > 0) {
        epf(&mut frame.planes, params, &frame.epf_sigma, frame.epf_stride, width, height, options.threads);
    }
    xyb_to_linear_rgb(&mut frame.planes, &header.transform, meta.tone_mapping.intensity_target)?;

    let alpha_index = meta.extra_channels.iter().position(|e| e.kind == ec_type::ALPHA && e.dim_shift == 0);
    let bits: u8 = if meta.bit_depth.bits_per_sample <= 8 { 8 } else { 16 };
    let max = (1u32 << bits) - 1;
    let color = if alpha_index.is_some() { ColorType::Rgba } else { ColorType::Rgb };
    let channels = color.channels();
    let (out_w, out_h) = (header.size.width as usize, header.size.height as usize);
    let mut samples = vec![0u16; out_w * out_h * channels];
    for (c, plane) in frame.planes.iter().enumerate() {
        for y in 0..out_h {
            for x in 0..out_w {
                let v = encode(plane.data[y * plane.width + x]).clamp(0.0, 1.0);
                samples[(y * out_w + x) * channels + c] = (v * max as f32 + 0.5) as u16;
            }
        }
    }
    if let Some(index) = alpha_index {
        let alpha_bits = meta.extra_channels[index].bit_depth.bits_per_sample.clamp(1, 31);
        let alpha_max = (1i64 << alpha_bits) - 1;
        let plane = &frame.extra_channels[index];
        for (i, &v) in plane.data.iter().enumerate() {
            samples[i * channels + 3] = rescale(v, alpha_max, i64::from(max));
        }
    }
    Image::from_samples(header.size.width, header.size.height, bits, color, samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder};
    use crate::{Limits, Scale};

    #[test]
    fn rescale_maps_between_depths() {
        assert_eq!(rescale(255, 255, 65535), 65535);
        assert_eq!(rescale(0, 255, 65535), 0);
        assert_eq!(rescale(300, 255, 255), 255);
        assert_eq!(rescale(-5, 255, 255), 0);
    }

    #[test]
    fn own_encoder_output_round_trips_through_decode_still() {
        let (w, h) = (17usize, 11usize);
        let data: Vec<u8> = (0..w * h * 4).map(|i| ((i * 7) % 251) as u8).collect();
        let mut file = Vec::new();
        JxlSimpleEncoder::new(&data, EncoderOptions::new(w, h, ColorSpace::RGBA, BitDepth::Eight)).encode(&mut file).unwrap();
        let options = DecodeOptions { scale: Scale::default(), limits: Limits::default(), threads: 1, partial: false };
        let image = decode_still(&file, &options).unwrap();
        assert_eq!((image.width() as usize, image.height() as usize), (w, h));
        assert_eq!(image.color(), ColorType::Rgba);
        match image.pixels() {
            crate::Pixels::U8(v) => assert_eq!(v, &data),
            crate::Pixels::U16(_) => panic!("8-bit image expected"),
        }
    }
}
