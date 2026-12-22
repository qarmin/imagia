//! The `Encode`, `EncodeFloat`, `Decode` and `decode_float` vocabulary imagia had before the formats moved here, over the functions of this crate, so the texture tests read as they did.
#![allow(dead_code, reason = "each test file uses a part of the shim")]

use std::sync::Arc;

use imagia::{BlockFormat, FloatImage, Image, Result};
use imagia_extras::{Extras, astc, ktx, ktx::Supercompression, pkm, vtf};

pub struct Decode;

impl Decode {
    #[allow(clippy::new_ret_no_self, reason = "a stand-in for imagia::Decode::new")]
    pub fn new(bytes: &[u8]) -> imagia::Decode<'_> {
        imagia::Decode::new(bytes).decoder(Arc::new(Extras))
    }
}

pub fn decode_float(bytes: &[u8]) -> Result<FloatImage> {
    Decode::new(bytes).run_float()
}

pub fn frames_float(bytes: &[u8]) -> Result<Vec<FloatImage>> {
    if imagia_extras::Format::detect(bytes) == Some(imagia_extras::Format::Ktx) {
        return ktx::decode_pages_float(bytes, &imagia_extras::default_options());
    }
    Ok(vec![decode_float(bytes)?])
}

#[derive(Debug, Clone, Copy)]
pub enum Encode {
    Imagia(imagia::Encode),
    Ktx,
    Ktx2,
    Ktx2Zlib,
    Ktx2Zstd,
    Ktx2ZstdMips,
    Ktx2Mips {
        zlib: bool,
    },
    Ktx2Block {
        format: BlockFormat,
        zlib: bool,
        mips: bool,
        srgb: bool,
    },
    Ktx2BlockZstd {
        format: BlockFormat,
        mips: bool,
        srgb: bool,
    },
    Ktx2Etc1 {
        zlib: bool,
        mips: bool,
        alpha: bool,
        srgb: bool,
    },
    Ktx2Etc2A1 {
        zlib: bool,
        mips: bool,
        srgb: bool,
    },
    Ktx2Eac {
        two_channels: bool,
        signed: bool,
        zlib: bool,
        mips: bool,
    },
    Ktx2Astc {
        block_width: u8,
        block_height: u8,
        srgb: bool,
        zlib: bool,
        mips: bool,
    },
    Astc {
        block_width: u8,
        block_height: u8,
    },
    Vtf,
    Pkm,
}

impl Encode {
    pub const PNG: Self = Self::Imagia(imagia::Encode::Png);

    pub fn dds_block(format: BlockFormat) -> Self {
        Self::Imagia(imagia::Encode::DdsBlock { format })
    }
}

impl From<imagia::Encode> for Encode {
    fn from(how: imagia::Encode) -> Self {
        Self::Imagia(how)
    }
}

const THREADS: usize = 0;

fn zlib(on: bool) -> Supercompression {
    Supercompression::zlib(on)
}

pub trait XEncode {
    fn xencode(&self, how: impl Into<Encode>) -> Result<Vec<u8>>;
}

impl XEncode for Image {
    fn xencode(&self, how: impl Into<Encode>) -> Result<Vec<u8>> {
        match how.into() {
            Encode::Imagia(how) => self.encode(how),
            Encode::Ktx => ktx::encode(self),
            Encode::Ktx2 => ktx::encode2(self, Supercompression::None, false),
            Encode::Ktx2Zlib => ktx::encode2(self, Supercompression::Zlib, false),
            Encode::Ktx2Zstd => ktx::encode2(self, Supercompression::Zstd, false),
            Encode::Ktx2ZstdMips => ktx::encode2(self, Supercompression::Zstd, true),
            Encode::Ktx2Mips { zlib: z } => ktx::encode2(self, zlib(z), true),
            Encode::Ktx2Block {
                format,
                zlib: z,
                mips,
                srgb,
            } => ktx::encode2_blocks(self, format, srgb, zlib(z), mips, THREADS),
            Encode::Ktx2BlockZstd { format, mips, srgb } => {
                ktx::encode2_blocks(self, format, srgb, Supercompression::Zstd, mips, THREADS)
            }
            Encode::Ktx2Etc1 {
                zlib: z,
                mips,
                alpha,
                srgb,
            } => ktx::encode2_etc1(self, alpha, srgb, zlib(z), mips),
            Encode::Ktx2Etc2A1 { zlib: z, mips, srgb } => ktx::encode2_etc2_a1(self, srgb, zlib(z), mips),
            Encode::Ktx2Eac {
                two_channels,
                signed,
                zlib: z,
                mips,
            } => ktx::encode2_eac(self, two_channels, signed, zlib(z), mips),
            Encode::Ktx2Astc {
                block_width,
                block_height,
                srgb,
                zlib: z,
                mips,
            } => ktx::encode2_astc(
                self,
                (u32::from(block_width), u32::from(block_height)),
                srgb,
                zlib(z),
                mips,
                THREADS,
            ),
            Encode::Astc {
                block_width,
                block_height,
            } => astc::encode(self, u32::from(block_width), u32::from(block_height), THREADS),
            Encode::Vtf => vtf::encode(self),
            Encode::Pkm => pkm::encode(self),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum EncodeFloat {
    Imagia(imagia::EncodeFloat),
    Ktx2 { half: bool, zlib: bool },
    Ktx2Zstd { half: bool },
    Ktx2Mips { half: bool, zlib: bool },
    Ktx2ZstdMips { half: bool },
    Ktx2Bc6h { signed: bool, zlib: bool, mips: bool },
}

impl EncodeFloat {
    pub const DDS_BC6H: Self = Self::Imagia(imagia::EncodeFloat::DdsBc6h);
    pub const DDS_BC6H_SIGNED: Self = Self::Imagia(imagia::EncodeFloat::DdsBc6hSigned);
}

pub trait XEncodeFloat {
    fn xencode(&self, how: EncodeFloat) -> Result<Vec<u8>>;
}

impl XEncodeFloat for FloatImage {
    fn xencode(&self, how: EncodeFloat) -> Result<Vec<u8>> {
        match how {
            EncodeFloat::Imagia(how) => self.encode(how),
            EncodeFloat::Ktx2 { half, zlib: z } => ktx::encode2_float(self, half, zlib(z), false),
            EncodeFloat::Ktx2Zstd { half } => ktx::encode2_float(self, half, Supercompression::Zstd, false),
            EncodeFloat::Ktx2Mips { half, zlib: z } => ktx::encode2_float(self, half, zlib(z), true),
            EncodeFloat::Ktx2ZstdMips { half } => ktx::encode2_float(self, half, Supercompression::Zstd, true),
            EncodeFloat::Ktx2Bc6h { signed, zlib: z, mips } => ktx::encode2_bc6h(self, signed, zlib(z), mips, THREADS),
        }
    }
}
