//! HEVC (H.265) decoder for still pictures and image sequences.
//!
//! The picture decoding modules (`bitreader`, `cabac`, `contexts`, `decoder`, `filters`, `nal`, `params`, `recon`,
//! `scan`, `sei`, `slice`, `syntax`) are vendored from heifer-hevc-dec 0.3.26 (<https://github.com/HarpeLm/Heifer>,
//! MIT OR Apache-2.0, see LICENSE_THIRD_PARTY) and are being improved in place; `mod.rs`, `hvcc.rs` and
//! the inter prediction (`inter`, `motion`, `refs`, `syntax/inter.rs`) are ours.

#![allow(missing_docs, clippy::all, clippy::pedantic, clippy::nursery, clippy::restriction)]

pub(crate) mod bitreader;
pub(crate) mod cabac;
pub(crate) mod contexts;
pub(crate) mod decoder;
pub(crate) mod filters;
pub(crate) mod inter;
#[cfg(target_arch = "x86_64")]
mod inter_avx2;
pub(crate) mod motion;
pub(crate) mod nal;
pub(crate) mod params;
pub(crate) mod recon;
pub(crate) mod refs;
pub(crate) mod scan;
pub(crate) mod sei;
pub(crate) mod slice;
pub(crate) mod syntax;
#[cfg(test)]
mod testutil;

use crate::prelude::*;

mod hvcc;

use core::fmt;

pub use hvcc::HevcConfig;

use crate::codecs::heif::{
    container::FourCc,
    decode::{CodecBackend, SequenceDecoder},
    image::{ChromaFormat, ColorInfo, YuvImage},
};

/// Errors produced while decoding an HEVC bitstream.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnexpectedEof,
    Invalid(&'static str),
    Unimplemented(&'static str),
    HashMismatch(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of bitstream"),
            Self::Invalid(m) => write!(f, "invalid bitstream: {m}"),
            Self::Unimplemented(m) => write!(f, "not implemented: {m}"),
            Self::HashMismatch(k) => write!(f, "decoded picture does not match its {k} hash"),
        }
    }
}

impl core::error::Error for Error {}

impl From<Error> for crate::codecs::heif::error::Error {
    fn from(e: Error) -> Self {
        match e {
            Error::UnexpectedEof => Self::Invalid("HEVC bitstream ended unexpectedly"),
            Error::Invalid(m) => Self::Invalid(m),
            Error::HashMismatch(_) => Self::Invalid("HEVC picture does not match the hash in its stream"),
            Error::Unimplemented(m) => Self::Unsupported(m),
        }
    }
}

/// Entry point for the differential fuzz target of the AVX2 interpolation (feature `fuzzing`).
#[cfg(all(feature = "fuzzing", target_arch = "x86_64"))]
#[doc(hidden)]
pub fn fuzz_inter_avx2(data: &[u8]) {
    inter::check_against_plain_code(data);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct HevcBackend {
    /// Fail when a picture does not match the hash its encoder put into the stream (few streams have one).
    pub verify_hash: bool,
    /// Threads of the in-loop filters of one large picture; 0 uses all CPUs, 1 stays on the calling thread.
    pub threads: usize,
    /// Largest coded picture, whose size need not be the one the container states; 0 and more than 2^27 mean 2^27.
    pub max_pixels: u64,
}

impl HevcBackend {
    fn options(&self) -> decoder::DecodeOptions {
        decoder::DecodeOptions {
            verify_hash: self.verify_hash,
            threads: self.threads,
            max_pixels: self.max_pixels.min(decoder::DEFAULT_MAX_PIXELS),
            ..Default::default()
        }
    }
}

impl CodecBackend for HevcBackend {
    fn handles(&self, item_type: FourCc) -> bool {
        matches!(&item_type, b"hvc1" | b"hev1")
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> crate::codecs::heif::error::Result<YuvImage> {
        let config = HevcConfig::parse(config)?;
        let stream = config.annex_b(payload)?;
        let frame = decoder::decode_picture(&stream, self.options())?;
        frame_to_yuv(&frame)
    }

    fn decode_partial(&self, config: &[u8], payload: &[u8]) -> crate::codecs::heif::error::Result<(YuvImage, u32)> {
        let stream = HevcConfig::parse(config)?.annex_b_lenient(payload)?;
        let picture = decoder::decode_picture_concealed(&stream, self.options())?;
        Ok((frame_to_yuv(&picture.frame)?, picture.valid_rows))
    }

    fn sequence_decoder<'b>(
        &'b self,
        config: &[u8],
    ) -> crate::codecs::heif::error::Result<Box<dyn SequenceDecoder + 'b>> {
        let config = HevcConfig::parse(config)?;
        Ok(Box::new(HevcSequence {
            length_size: config.length_size,
            decoder: decoder::StreamDecoder::sequence(self.options()),
            parameter_sets: config.annex_b(&[])?,
        }))
    }

    fn alpha_honors_range(&self) -> bool {
        false
    }
}

/// Samples of an HEVC image sequence through one decoder, so predicted pictures find their references.
struct HevcSequence {
    length_size: u8,
    decoder: decoder::StreamDecoder,
    /// Those of the configuration, given to the decoder with the first sample.
    parameter_sets: Vec<u8>,
}

impl SequenceDecoder for HevcSequence {
    fn decode(&mut self, payload: &[u8]) -> crate::codecs::heif::error::Result<YuvImage> {
        self.decode_shown(payload)?
            .ok_or(crate::codecs::heif::error::Error::Invalid(
                "HEVC picture without its references",
            ))
    }

    fn decode_shown(&mut self, payload: &[u8]) -> crate::codecs::heif::error::Result<Option<YuvImage>> {
        let mut stream = core::mem::take(&mut self.parameter_sets);
        hvcc::append_units(&mut stream, payload, self.length_size, false)?;
        let picture = self.decoder.decode(&stream)?;
        picture.map(|(picture, _)| frame_to_yuv(&picture.frame)).transpose()
    }
}

fn frame_to_yuv(frame: &recon::Frame) -> crate::codecs::heif::error::Result<YuvImage> {
    let chroma = match frame.chroma_format {
        0 => ChromaFormat::Monochrome,
        1 => ChromaFormat::Yuv420,
        2 => ChromaFormat::Yuv422,
        _ => ChromaFormat::Yuv444,
    };
    let depth = frame.bit_depth[0];
    let mut planes = frame.planes.clone();
    if chroma != ChromaFormat::Monochrome && frame.bit_depth[1] != depth {
        let (from, to) = (u32::from(frame.bit_depth[1]), u32::from(depth));
        for p in planes.iter_mut().skip(1) {
            for v in p.iter_mut() {
                *v = if to >= from {
                    *v << (to - from)
                } else {
                    *v >> (from - to)
                };
            }
        }
    }
    let mut yuv = YuvImage::new(frame.widths[0], frame.heights[0], depth, chroma)?;
    if planes.iter().zip(yuv.planes.iter()).any(|(a, b)| a.len() != b.len()) {
        return Err(crate::codecs::heif::error::Error::Invalid("HEVC plane size mismatch"));
    }
    yuv.planes = planes;
    yuv.color = ColorInfo {
        matrix: u16::from(frame.matrix_coeffs),
        full_range: frame.full_range,
        ..ColorInfo::default()
    };
    Ok(yuv)
}
