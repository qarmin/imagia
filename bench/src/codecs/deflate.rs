//! Deflated Explicit VR Little Endian deflates the whole dataset; here only the native pixel bytes, which
//! is what dominates an image object.

use std::io::{Read, Write};

use anyhow::{Result, ensure};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use super::{Decoder, Encoder, Format, Lang, Library};
use crate::image::{Image, Shape};

pub const TS: &str = "1.2.840.10008.1.2.1.99";

const ZLIB_RS: Library = Library {
    name: "zlib-rs (flate2)",
    version: "0.6",
    lang: Lang::Rust,
    safe: false,
};

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    [1, 6, 9]
        .into_iter()
        .map(|level| Box::new(Deflate { level }) as Box<dyn Encoder>)
        .collect()
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    vec![Box::new(Inflate)]
}

struct Deflate {
    level: u32,
}

impl Encoder for Deflate {
    fn name(&self) -> String {
        format!("deflate l{}", self.level)
    }
    fn format(&self) -> Format {
        Format::Deflate
    }
    fn transfer_syntax(&self) -> &'static str {
        TS
    }
    fn library(&self) -> Library {
        ZLIB_RS
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::new(self.level));
        enc.write_all(&image.native_bytes())?;
        Ok(enc.finish()?)
    }
}

struct Inflate;

impl Decoder for Inflate {
    fn name(&self) -> String {
        "zlib-rs".into()
    }
    fn format(&self) -> Format {
        Format::Deflate
    }
    fn library(&self) -> Library {
        ZLIB_RS
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let mut out = Vec::with_capacity(shape.native_bytes());
        DeflateDecoder::new(stream).read_to_end(&mut out)?;
        ensure!(out.len() == shape.native_bytes(), "{} bytes", out.len());
        Image::from_bytes(shape, &out)
    }
}
