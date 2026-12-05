//! Still images: the first frame of a codestream converted to an `Image`. Only the supported subset (single modular frame without XYB, upsampling or cropping) decodes yet.

use super::bitreader::BitReader;
use super::container;
use super::frame::FrameType;
use super::frame_decode::decode_modular_frame;
use super::headers::{ec_type, colour_space};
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
    if meta.xyb_encoded {
        return Err(Error::unsupported(CODEC, "XYB encoded images"));
    }
    let at = reader.bit_position() / 8;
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
