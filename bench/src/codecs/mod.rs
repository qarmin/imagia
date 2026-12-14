pub mod deflate;
pub mod htj2k;
pub mod imagia;
pub mod j2k;
pub mod jpeg_lossless;
pub mod jpegls;
pub mod jxl;
#[cfg(feature = "c-reference")]
pub mod openjph_ffi;
pub mod rle;

use std::fmt;

use crate::{
    error::Result,
    image::{Image, Shape},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lang {
    Rust,
    C,
    Cpp,
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Cpp => "C++",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Library {
    pub name: &'static str,
    pub version: &'static str,
    pub lang: Lang,
    /// `forbid(unsafe_code)` in the codec itself (always false for C/C++).
    pub safe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    JpegLossless,
    JpegLs,
    Jpeg2000,
    Htj2k,
    JpegXl,
    Rle,
    Deflate,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::JpegLossless => "JPEG Lossless (T.81 p.14)",
            Self::JpegLs => "JPEG-LS",
            Self::Jpeg2000 => "JPEG 2000",
            Self::Htj2k => "HTJ2K",
            Self::JpegXl => "JPEG XL",
            Self::Rle => "RLE",
            Self::Deflate => "Deflate",
        })
    }
}

pub trait Encoder: Send + Sync {
    /// Unique name including the options, e.g. `openjpeg-c r6 cb64`.
    fn name(&self) -> String;
    fn format(&self) -> Format;
    fn transfer_syntax(&self) -> &'static str;
    fn library(&self) -> Library;
    fn supports(&self, shape: Shape) -> bool;
    fn encode(&self, image: &Image) -> Result<Vec<u8>>;
}

pub trait Decoder: Send + Sync {
    fn name(&self) -> String;
    fn format(&self) -> Format;
    fn library(&self) -> Library;
    fn supports(&self, shape: Shape) -> bool;
    /// `shape` is what DICOM would tell the decoder (Rows, Columns, Bits Stored, Photometric).
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image>;
}

pub fn gray(shape: Shape) -> bool {
    shape.photometric == crate::image::Photometric::Monochrome
}

pub fn all_encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = Vec::new();
    all.extend(jpeg_lossless::encoders());
    all.extend(jpegls::encoders());
    all.extend(j2k::encoders());
    all.extend(htj2k::encoders());
    all.extend(jxl::encoders());
    all.extend(rle::encoders());
    all.extend(deflate::encoders());
    all
}

pub fn all_decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = Vec::new();
    all.extend(jpeg_lossless::decoders());
    all.extend(jpegls::decoders());
    all.extend(j2k::decoders());
    all.extend(htj2k::decoders());
    all.extend(jxl::decoders());
    all.extend(rle::decoders());
    all.extend(deflate::decoders());
    all
}
