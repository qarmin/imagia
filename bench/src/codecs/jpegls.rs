#![cfg_attr(not(feature = "c-reference"), allow(dead_code, unused_imports))]

#[cfg(feature = "c-reference")]
use charls::{CharLS, InterleaveMode};
use codecsls::jpegls::{self, FrameInfo, Interleave};

use super::{
    Decoder, Encoder, Format, Lang, Library, gray,
    imagia::{ImagiaDecoder, ImagiaEncoder, any},
};
use crate::{
    error::{BenchError, Result, ensure},
    image::{Image, Photometric, Shape},
};

pub const TS: &str = "1.2.840.10008.1.2.4.80";

const BACKEND: &str = "imagia (codecsls)";
const CODECSLS: Library = Library {
    name: "codecsls",
    version: "0.1.0",
    lang: Lang::Rust,
    safe: true,
};
const DCMNORM: Library = Library {
    name: "dcmnorm-jpegls",
    version: "0.22.4",
    lang: Lang::Rust,
    safe: true,
};
const CHARLS: Library = Library {
    name: "CharLS",
    version: "2.4.5 (charls-sys)",
    lang: Lang::Cpp,
    safe: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ilv {
    None,
    Line,
    Sample,
}

impl Ilv {
    const ALL: [Self; 3] = [Self::None, Self::Line, Self::Sample];

    fn label(self) -> &'static str {
        match self {
            Self::None => "ilv0",
            Self::Line => "ilv1",
            Self::Sample => "ilv2",
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Line => 1,
            Self::Sample => 2,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Impl {
    Codecsls,
    Dcmnorm,
    Charls,
}

impl Impl {
    fn library(self) -> Library {
        match self {
            Self::Codecsls => CODECSLS,
            Self::Dcmnorm => DCMNORM,
            Self::Charls => CHARLS,
        }
    }

    fn short(self) -> &'static str {
        match self {
            Self::Codecsls => "codecsls",
            Self::Dcmnorm => "dcmnorm-jpegls",
            Self::Charls => "charls",
        }
    }
}

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = vec![Box::new(ImagiaEncoder {
        name: "imagia jpeg-ls".into(),
        how: imagia::Encode::JpegLs,
        format: Format::JpegLs,
        ts: TS,
        backend: BACKEND,
        supports: any,
    })];
    let imps: &[Impl] = if cfg!(feature = "c-reference") {
        &[Impl::Codecsls, Impl::Dcmnorm, Impl::Charls]
    } else {
        &[Impl::Codecsls, Impl::Dcmnorm]
    };
    for &imp in imps {
        all.push(Box::new(Ls {
            imp,
            ilv: Ilv::Line,
            color: false,
        }));
        for ilv in Ilv::ALL {
            all.push(Box::new(Ls { imp, ilv, color: true }));
        }
    }
    all
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = vec![
        Box::new(ImagiaDecoder {
            format: Format::JpegLs,
            backend: BACKEND,
        }),
        Box::new(LsDecoder { imp: Impl::Dcmnorm }),
    ];
    if cfg!(feature = "c-reference") {
        all.push(Box::new(LsDecoder { imp: Impl::Charls }));
    }
    all
}

/// Gray encoders get one entry (interleave is meaningless), colour ones one per interleave mode.
struct Ls {
    imp: Impl,
    ilv: Ilv,
    color: bool,
}

fn frame(shape: Shape) -> FrameInfo {
    FrameInfo {
        width: u32::from(shape.width),
        height: u32::from(shape.height),
        bits_per_sample: shape.bits,
        components: shape.components() as u8,
    }
}

fn planar_bytes(image: &Image) -> Vec<u8> {
    let planes = image.planes();
    let bytes = |s: u16| {
        if image.shape.bits <= 8 {
            vec![s as u8]
        } else {
            s.to_le_bytes().to_vec()
        }
    };
    planes.iter().flatten().flat_map(|&s| bytes(s)).collect()
}

impl Encoder for Ls {
    fn name(&self) -> String {
        if self.color {
            format!("{} {}", self.imp.short(), self.ilv.label())
        } else {
            self.imp.short().into()
        }
    }
    fn format(&self) -> Format {
        Format::JpegLs
    }
    fn transfer_syntax(&self) -> &'static str {
        TS
    }
    fn library(&self) -> Library {
        self.imp.library()
    }
    fn supports(&self, shape: Shape) -> bool {
        shape.bits >= 2 && (gray(shape) != self.color)
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        let s = image.shape;
        match self.imp {
            Impl::Codecsls => {
                let ilv = match self.ilv {
                    Ilv::None => Interleave::None,
                    Ilv::Line => Interleave::Line,
                    Ilv::Sample => Interleave::Sample,
                };
                Ok(jpegls::encode_interleaved(frame(s), ilv, &image.native_bytes())?)
            }
            Impl::Dcmnorm => {
                let data = if self.ilv == Ilv::None && !gray(s) {
                    planar_bytes(image)
                } else {
                    image.native_bytes()
                };
                let ilv = if gray(s) { 0 } else { self.ilv.code() };
                Ok(dcmnorm_jpegls::encode_bytes(
                    &data,
                    u32::from(s.width),
                    u32::from(s.height),
                    s.components() as u8,
                    s.bits,
                    0,
                    ilv,
                )?)
            }
            #[cfg(not(feature = "c-reference"))]
            Impl::Charls => unreachable!("CharLS needs the c-reference feature"),
            #[cfg(feature = "c-reference")]
            Impl::Charls => {
                let mut codec = CharLS::default();
                if !gray(s) {
                    codec.set_interleave_mode(match self.ilv {
                        Ilv::None => InterleaveMode::None,
                        Ilv::Line => InterleaveMode::Line,
                        Ilv::Sample => InterleaveMode::Sample,
                    })?;
                }
                let data = if self.ilv == Ilv::None && !gray(s) {
                    planar_bytes(image)
                } else {
                    image.native_bytes()
                };
                let info = charls::FrameInfo {
                    width: u32::from(s.width),
                    height: u32::from(s.height),
                    bits_per_sample: i32::from(s.bits),
                    component_count: s.components() as i32,
                };
                Ok(codec.encode(info, 0, &data)?)
            }
        }
    }
}

struct LsDecoder {
    imp: Impl,
}

/// ILV of the first SOS segment.
fn interleave_of(stream: &[u8]) -> Result<u8> {
    let at = stream
        .windows(2)
        .position(|w| w == [0xFF, 0xDA])
        .ok_or(BenchError::Missing("no SOS"))?;
    let ns = usize::from(*stream.get(at + 4).ok_or(BenchError::Missing("short SOS"))?);
    stream
        .get(at + 5 + 2 * ns + 1)
        .copied()
        .ok_or(BenchError::Missing("short SOS"))
}

impl Decoder for LsDecoder {
    fn name(&self) -> String {
        self.imp.short().into()
    }
    fn format(&self) -> Format {
        Format::JpegLs
    }
    fn library(&self) -> Library {
        self.imp.library()
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        match self.imp {
            Impl::Codecsls => {
                let decoder = jpegls::Decoder::new(stream)?;
                let f = decoder.frame();
                ensure!(decoder.near() == 0, "near-lossless");
                ensure!(f == frame(shape), "frame {f:?}");
                Image::from_bytes(shape, &decoder.decode()?)
            }
            Impl::Dcmnorm => {
                let (bytes, info) =
                    dcmnorm_jpegls::decode_to_interleaved_bytes_with_options(stream, &Default::default())
                        .map_err(|e| BenchError::codec_debug("dcmnorm-jpegls", &e))?;
                ensure!(info.near == 0, "near-lossless");
                Image::from_bytes(shape, &bytes)
            }
            #[cfg(not(feature = "c-reference"))]
            Impl::Charls => unreachable!("CharLS needs the c-reference feature"),
            #[cfg(feature = "c-reference")]
            Impl::Charls => {
                let info = CharLS::default().get_frame_info(stream)?;
                ensure!(
                    info.width == u32::from(shape.width)
                        && info.height == u32::from(shape.height)
                        && info.bits_per_sample == i32::from(shape.bits)
                        && info.component_count == shape.components() as i32,
                    "frame {info:?}"
                );
                let planar = shape.photometric == Photometric::Rgb && interleave_of(stream)? == 0;
                let bytes = CharLS::default().decode(stream)?;
                if planar {
                    let single = Shape {
                        photometric: Photometric::Monochrome,
                        ..shape
                    };
                    let plane_bytes = single.native_bytes();
                    let planes = bytes
                        .chunks_exact(plane_bytes)
                        .map(|chunk| Image::from_bytes(single, chunk).map(|i| i.samples))
                        .collect::<Result<Vec<_>>>()?;
                    Image::from_planes(shape, &planes)
                } else {
                    Image::from_bytes(shape, &bytes)
                }
            }
        }
    }
}
