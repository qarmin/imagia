//! imgalifier itself: the encoder and decoder each format gets in the library.

use anyhow::Result;
use imgalifier::dicom::{FrameShape, TransferSyntax, decode_frame};

use super::{Decoder, Encoder, Format, Lang, Library};
use crate::image::{Image, Photometric, Shape};

pub fn library(backend: &'static str) -> Library {
    Library {
        name: backend,
        version: "this repo",
        lang: Lang::Rust,
        safe: true,
    }
}

pub struct ImgalifierEncoder {
    pub name: String,
    pub how: imgalifier::Encode,
    pub format: Format,
    pub ts: &'static str,
    pub backend: &'static str,
    pub supports: fn(Shape) -> bool,
}

impl Encoder for ImgalifierEncoder {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn format(&self) -> Format {
        self.format
    }
    fn transfer_syntax(&self) -> &'static str {
        self.ts
    }
    fn library(&self) -> Library {
        library(self.backend)
    }
    fn supports(&self, shape: Shape) -> bool {
        (self.supports)(shape)
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        Ok(image.to_imgalifier().encode(self.how)?)
    }
}

pub struct ImgalifierDecoder {
    pub format: Format,
    pub backend: &'static str,
}

fn transfer_syntax(format: Format) -> TransferSyntax {
    match format {
        Format::JpegLossless => TransferSyntax::JpegLossless,
        Format::JpegLs => TransferSyntax::JpegLsLossless,
        Format::Jpeg2000 => TransferSyntax::Jpeg2000Lossless,
        Format::Htj2k => TransferSyntax::Htj2kLossless,
        Format::JpegXl => TransferSyntax::JpegXlLossless,
        Format::Rle => TransferSyntax::RleLossless,
        Format::Deflate => TransferSyntax::DeflatedExplicitVrLittleEndian,
    }
}

impl Decoder for ImgalifierDecoder {
    fn name(&self) -> String {
        "imgalifier".into()
    }
    fn format(&self) -> Format {
        self.format
    }
    fn library(&self) -> Library {
        library(self.backend)
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let color = match shape.photometric {
            Photometric::Monochrome => imgalifier::ColorType::Gray,
            Photometric::Rgb => imgalifier::ColorType::Rgb,
        };
        let frame = FrameShape {
            width: u32::from(shape.width),
            height: u32::from(shape.height),
            bits_stored: shape.bits,
            color,
        };
        Image::from_imgalifier(&decode_frame(transfer_syntax(self.format), stream, frame)?)
    }
}

pub fn any(shape: Shape) -> bool {
    shape.bits >= 2
}

pub fn gray_or_rgb(shape: Shape) -> bool {
    shape.bits >= 2
}

pub fn eight_or_sixteen(_shape: Shape) -> bool {
    true
}
