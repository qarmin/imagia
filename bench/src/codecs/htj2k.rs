#![cfg_attr(not(feature = "c-reference"), allow(dead_code, unused_imports))]

use htj2k::{
    codestream::{Codestream, Encoder as HtEncoder},
    types::Point,
};

#[cfg(feature = "c-reference")]
use super::j2k::OpenjpegDecoder;
#[cfg(feature = "c-reference")]
use super::openjph_ffi as ffi;
use super::{
    Decoder, Encoder, Format, Lang, Library, gray,
    imagia::{ImagiaDecoder, ImagiaEncoder, gray_or_rgb},
    j2k::openjp2_decoder,
};
use crate::{
    error::{BenchError, Result, ensure},
    image::{Image, Shape},
};

pub const TS_LOSSLESS: &str = "1.2.840.10008.1.2.4.201";
pub const TS_LOSSLESS_RPCL: &str = "1.2.840.10008.1.2.4.202";

const HTJ2K: Library = Library {
    name: "htj2k (Rust port of OpenJPH)",
    version: "0.1.1",
    lang: Lang::Rust,
    safe: true,
};
const OPENJPH: Library = Library {
    name: "OpenJPH",
    version: "0.33.0",
    lang: Lang::Cpp,
    safe: false,
};
const OPENJPH_COMMENT: &str = "OpenJPH Ver 0.33.0.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Options {
    decompositions: u32,
    block: (u32, u32),
    rpcl: bool,
    color_transform: bool,
}

impl Options {
    const DEFAULT: Self = Self {
        decompositions: 5,
        block: (64, 64),
        rpcl: false,
        color_transform: true,
    };

    fn label(self, color: bool) -> String {
        let mut s = format!("d{} b{}x{}", self.decompositions, self.block.0, self.block.1);
        if self.rpcl {
            s.push_str(" rpcl");
        }
        if color && !self.color_transform {
            s.push_str(" noct");
        }
        s
    }

    fn decompositions_for(self, shape: Shape) -> u32 {
        self.decompositions.min(u16::min(shape.width, shape.height).ilog2())
    }
}

const VARIANTS: [Options; 5] = [
    Options::DEFAULT,
    Options {
        rpcl: true,
        ..Options::DEFAULT
    },
    Options {
        decompositions: 2,
        ..Options::DEFAULT
    },
    Options {
        block: (32, 32),
        ..Options::DEFAULT
    },
    Options {
        color_transform: false,
        ..Options::DEFAULT
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Impl {
    Rust,
    OpenJph,
}

const BACKEND: &str = "imagia (htj2k)";

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = vec![Box::new(ImagiaEncoder {
        name: "imagia htj2k d5 rpcl".into(),
        how: imagia::Encode::HTJ2K_DEFAULT,
        format: Format::Htj2k,
        ts: TS_LOSSLESS_RPCL,
        backend: BACKEND,
        supports: gray_or_rgb,
    })];
    let imps: &[Impl] = if cfg!(feature = "c-reference") {
        &[Impl::Rust, Impl::OpenJph]
    } else {
        &[Impl::Rust]
    };
    for &imp in imps {
        for options in VARIANTS {
            for color in [false, true] {
                // imagia is htj2k with d5 b64x64 rpcl
                if imp == Impl::Rust
                    && options
                        == (Options {
                            rpcl: true,
                            ..Options::DEFAULT
                        })
                {
                    continue;
                }
                if color || options.color_transform {
                    all.push(Box::new(Ht { imp, options, color }));
                }
            }
        }
    }
    all
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = vec![
        Box::new(ImagiaDecoder {
            format: Format::Htj2k,
            backend: BACKEND,
        }),
        openjp2_decoder(Format::Htj2k),
    ];
    #[cfg(feature = "c-reference")]
    {
        all.push(Box::new(HtDecoder { imp: Impl::OpenJph }));
        all.push(Box::new(OpenjpegDecoder { format: Format::Htj2k }));
    }
    all
}

struct Ht {
    imp: Impl,
    options: Options,
    color: bool,
}

impl Encoder for Ht {
    fn name(&self) -> String {
        let imp = match self.imp {
            Impl::Rust => "htj2k",
            Impl::OpenJph => "openjph-cpp",
        };
        format!("{imp} {}", self.options.label(self.color))
    }
    fn format(&self) -> Format {
        Format::Htj2k
    }
    fn transfer_syntax(&self) -> &'static str {
        if self.options.rpcl {
            TS_LOSSLESS_RPCL
        } else {
            TS_LOSSLESS
        }
    }
    fn library(&self) -> Library {
        match self.imp {
            Impl::Rust => HTJ2K,
            Impl::OpenJph => OPENJPH,
        }
    }
    fn supports(&self, shape: Shape) -> bool {
        gray(shape) != self.color
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        match self.imp {
            Impl::Rust => encode_rust(image, self.options),
            #[cfg(feature = "c-reference")]
            Impl::OpenJph => encode_openjph(image, self.options),
            #[cfg(not(feature = "c-reference"))]
            Impl::OpenJph => unreachable!("OpenJPH needs the c-reference feature"),
        }
    }
}

fn encode_rust(image: &Image, o: Options) -> Result<Vec<u8>> {
    let s = image.shape;
    let comps = s.components();
    let ht = |e: htj2k::Error| BenchError::codec("htj2k", &e);
    let mut enc = HtEncoder::new();
    let siz = enc.access_siz_mut().map_err(ht)?;
    siz.set_image_extent(Point::new(u32::from(s.width), u32::from(s.height)));
    siz.set_num_components(comps as u32);
    for c in 0..comps as u32 {
        siz.set_component(c, Point::new(1, 1), u32::from(s.bits), false)
            .map_err(ht)?;
    }
    let cod = enc.access_cod_mut().map_err(ht)?;
    cod.set_reversible(true);
    cod.set_color_transform(comps == 3 && o.color_transform);
    cod.set_block_dims(o.block.0, o.block.1).map_err(ht)?;
    cod.set_num_decomposition(o.decompositions_for(s)).map_err(ht)?;
    cod.set_progression_order(if o.rpcl { "RPCL" } else { "LRCP" })
        .map_err(ht)?;
    enc.set_planar(false).map_err(ht)?;
    enc.set_version_comment(Some(OPENJPH_COMMENT)).map_err(ht)?;
    let mut out = Vec::with_capacity(image.samples.len());
    enc.write_headers(&mut out, &[]).map_err(ht)?;
    let width = usize::from(s.width);
    let mut rows = vec![0_usize; comps];
    while let Some((comp, line)) = enc.exchange().map_err(ht)? {
        let c = comp as usize;
        let start = rows[c] * width * comps + c;
        for (x, d) in line.iter_mut().enumerate().take(width) {
            *d = i32::from(image.samples[start + x * comps]);
        }
        rows[c] += 1;
    }
    enc.flush(&mut out).map_err(ht)?;
    Ok(out)
}

#[cfg(feature = "c-reference")]
fn encode_openjph(image: &Image, o: Options) -> Result<Vec<u8>> {
    let s = image.shape;
    let mut out: *mut u8 = std::ptr::null_mut();
    let mut len = 0_usize;
    // SAFETY: samples hold width*height*comps values; the shim allocates `out` with malloc.
    let rc = unsafe {
        ffi::ojph_shim_encode(
            image.samples.as_ptr(),
            u32::from(s.width),
            u32::from(s.height),
            s.components() as u32,
            u32::from(s.bits),
            o.decompositions_for(s),
            o.block.0,
            o.block.1,
            i32::from(o.rpcl),
            i32::from(o.color_transform),
            &raw mut out,
            &raw mut len,
        )
    };
    ensure!(rc == 0 && !out.is_null(), "OpenJPH encode failed ({rc})");
    // SAFETY: the shim wrote len bytes.
    let bytes = unsafe { std::slice::from_raw_parts(out, len) }.to_vec();
    // SAFETY: allocated by the shim.
    unsafe { ffi::ojph_shim_free(out) };
    Ok(bytes)
}

struct HtDecoder {
    imp: Impl,
}

impl Decoder for HtDecoder {
    fn name(&self) -> String {
        match self.imp {
            Impl::Rust => "htj2k".into(),
            Impl::OpenJph => "openjph-cpp".into(),
        }
    }
    fn format(&self) -> Format {
        Format::Htj2k
    }
    fn library(&self) -> Library {
        match self.imp {
            Impl::Rust => HTJ2K,
            Impl::OpenJph => OPENJPH,
        }
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        match self.imp {
            Impl::Rust => decode_rust(stream, shape),
            #[cfg(not(feature = "c-reference"))]
            Impl::OpenJph => unreachable!("OpenJPH needs the c-reference feature"),
            #[cfg(feature = "c-reference")]
            Impl::OpenJph => {
                let mut samples = vec![0_u16; shape.samples()];
                // SAFETY: the destination holds the full frame.
                let rc = unsafe {
                    ffi::ojph_shim_decode(
                        stream.as_ptr(),
                        stream.len(),
                        samples.as_mut_ptr(),
                        u32::from(shape.width),
                        u32::from(shape.height),
                        shape.components() as u32,
                    )
                };
                ensure!(rc == 0, "OpenJPH decode failed ({rc})");
                Image::new(shape, samples)
            }
        }
    }
}

fn decode_rust(stream: &[u8], shape: Shape) -> Result<Image> {
    let ht = |e: htj2k::Error| BenchError::codec("htj2k", &e);
    let mut cs = Codestream::new();
    cs.set_memory_limit(2 << 30);
    cs.read_headers(stream).map_err(ht)?;
    cs.create().map_err(ht)?;
    let comps = shape.components();
    let width = usize::from(shape.width);
    let mut samples = vec![0_u16; shape.samples()];
    let mut rows = vec![0_usize; comps];
    while let Some((comp, line)) = cs.pull().map_err(ht)? {
        let c = comp as usize;
        ensure!(c < comps, "component {c}");
        let start = rows[c] * width * comps + c;
        ensure!(start < samples.len() + c, "too many lines");
        for (x, &v) in line.i32().iter().take(width).enumerate() {
            samples[start + x * comps] = u16::try_from(v).map_err(|_| BenchError::Invalid(format!("sample {v}")))?;
        }
        rows[c] += 1;
    }
    Image::new(shape, samples)
}
