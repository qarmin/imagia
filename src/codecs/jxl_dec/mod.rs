//! JPEG XL decoder of our own, used by `jxl.rs` for every decode.
//!
//! Done: bit reader, container, headers, entropy coding, ICC, frame header and TOC, modular and `VarDCT` frames, restoration filters, upsampling, patches, splines, noise, blending, LF frames, chroma subsampling and animation; `verify/tests/jxl_own_differential.rs` compares the output with jxl-oxide.

use crate::prelude::*;
pub(crate) mod ans;
pub(crate) mod bitreader;
mod blend;
mod canvas;
mod colour;
mod compose;
mod container;
pub(crate) mod entropy;
mod frame;
mod frame_decode;
pub(crate) mod headers;
pub(crate) mod icc;
mod icc_strip;
pub(crate) mod modular;
mod noise;
mod patches;
mod prefix;
mod render;
mod splines;
pub(crate) mod still;
mod upsample;
mod upsample_tables;
pub(crate) mod vardct;

use bitreader::BitReader;
use headers::ImageHeader;

use crate::Result;

/// Everything before the first frame: image header and the embedded ICC profile.
pub(crate) struct Preamble {
    pub header: ImageHeader,
    pub icc: Option<Vec<u8>>,
}

/// Reads the preamble; `r` starts right after the 0xFF0A signature and ends at the first frame (byte aligned).
pub(crate) fn read_preamble(r: &mut BitReader) -> Result<Preamble> {
    let header = ImageHeader::parse(r)?;
    let icc = if header.metadata.colour.want_icc {
        Some(icc::decode(&icc::read_stream(r)?)?)
    } else {
        None
    };
    r.zero_pad_to_byte()?;
    Ok(Preamble { header, icc })
}

/// The codestream of `bytes` (container or bare) without its ICC profile; `None` when it has none.
pub(crate) fn strip_icc(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let stripped = icc_strip::strip(&container::codestream(bytes)?)?;
    stripped
        .map(|codestream| container::replace_codestream(bytes, &codestream))
        .transpose()
}

/// The file (container or bare) with `profile` as the embedded ICC profile of its codestream header.
pub(crate) fn embed_icc(bytes: &[u8], profile: &[u8]) -> Result<Vec<u8>> {
    let codestream = container::codestream(bytes)?;
    let plain = icc_strip::strip(&codestream)?;
    let embedded = super::jxl_lossy::icc::embed(plain.as_deref().unwrap_or(&codestream), profile)?;
    container::replace_codestream(bytes, &embedded)
}

/// Preamble of the first codestream in `bytes` (container or bare).
pub(crate) fn read_header(bytes: &[u8]) -> Result<Preamble> {
    let stream = container::codestream(bytes)?;
    let body = stream.strip_prefix(&[0xFF, 0x0A]).ok_or_else(|| {
        crate::Error::corrupt("jxl", "missing codestream signature").with_kind(crate::ErrorKind::BadHeader)
    })?;
    read_preamble(&mut BitReader::new(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder};

    fn picture(width: usize, height: usize, channels: usize) -> Vec<u8> {
        let mut state = 0x1234_5678u32;
        let mut out = Vec::with_capacity(width * height * channels);
        for y in 0..height {
            for x in 0..width {
                for c in 0..channels {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let noise = (state >> 29) as usize;
                    out.push(((x * 3 + y * 5 + c * 40 + noise) % 256) as u8);
                }
            }
        }
        out
    }

    fn decode_with_own_decoder(
        data: &[u8],
        width: usize,
        height: usize,
        space: ColorSpace,
        threads: usize,
    ) -> Vec<Channel> {
        let options = EncoderOptions::new(width, height, space, BitDepth::Eight);
        let mut file = Vec::new();
        JxlSimpleEncoder::new(data, options).encode(&mut file).expect("encode");
        let stream = container::codestream(&file).expect("codestream");
        let body = stream.strip_prefix(&[0xFF, 0x0A]).expect("signature");
        let mut r = BitReader::new(body);
        let preamble = read_preamble(&mut r).expect("preamble");
        assert_eq!(
            (
                preamble.header.size.width as usize,
                preamble.header.size.height as usize
            ),
            (width, height)
        );
        let at = r.bit_position() / 8;
        frame_decode::decode_modular_frame(body, at, &preamble.header, &crate::Limits::default(), threads, false)
            .expect("frame")
            .channels
    }

    use modular::transform::Channel;

    fn assert_planes_match(channels: &[Channel], data: &[u8], width: usize, height: usize, count: usize) {
        assert_eq!(channels.len(), count);
        for (c, channel) in channels.iter().enumerate() {
            assert_eq!((channel.info.width, channel.info.height), (width, height));
            for i in 0..width * height {
                assert_eq!(
                    channel.data[i],
                    i32::from(data[i * count + c]),
                    "channel {c} sample {i}"
                );
            }
        }
    }

    #[test]
    fn decodes_a_small_rgb_image_written_by_the_own_encoder() {
        let data = picture(20, 13, 3);
        let channels = decode_with_own_decoder(&data, 20, 13, ColorSpace::RGB, 1);
        assert_planes_match(&channels, &data, 20, 13, 3);
    }

    #[test]
    fn decodes_a_gray_image() {
        let data = picture(33, 9, 1);
        let channels = decode_with_own_decoder(&data, 33, 9, ColorSpace::Luma, 1);
        assert_planes_match(&channels, &data, 33, 9, 1);
    }

    #[test]
    fn decodes_a_multi_group_rgba_image_with_threads() {
        let data = picture(300, 270, 4);
        let channels = decode_with_own_decoder(&data, 300, 270, ColorSpace::RGBA, 3);
        assert_planes_match(&channels, &data, 300, 270, 4);
    }
}
