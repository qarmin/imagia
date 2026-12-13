#![cfg_attr(not(feature = "c-reference"), allow(dead_code, unused_imports))]

#[cfg(feature = "c-reference")]
use std::ffi::c_void;

use openjp2::{
    ColorSpace, CoreImage, CoreImageComp, DecodeParameters, EncodeParameters, Image as J2kImage, ProgressionOrder,
};
#[cfg(feature = "c-reference")]
use openjpeg_sys as opj;

use super::{
    Decoder, Encoder, Format, Lang, Library, gray,
    imagia::{ImagiaDecoder, ImagiaEncoder, gray_or_rgb},
};
use crate::{
    error::{BenchError, Result, bail, ensure},
    image::{Image, Shape},
};

pub const TS: &str = "1.2.840.10008.1.2.4.90";

const BACKEND: &str = "imagia (openjp2)";
pub const OPENJP2: Library = Library {
    name: "openjp2 (Rust port of OpenJPEG)",
    version: "0.7.2",
    lang: Lang::Rust,
    safe: true,
};
pub const OPENJPEG: Library = Library {
    name: "OpenJPEG",
    version: "2.5.3 (openjpeg-sys)",
    lang: Lang::C,
    safe: false,
};
const HAYRO: Library = Library {
    name: "hayro-jpeg2000",
    version: "0.5.0",
    lang: Lang::Rust,
    safe: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub resolutions: u32,
    pub codeblock: u32,
    pub rpcl: bool,
    pub mct: bool,
}

impl Options {
    const DEFAULT: Self = Self {
        resolutions: 6,
        codeblock: 64,
        rpcl: false,
        mct: true,
    };

    fn label(self, shape_color: bool) -> String {
        let mut s = format!("r{} cb{}", self.resolutions, self.codeblock);
        if self.rpcl {
            s.push_str(" rpcl");
        }
        if shape_color && !self.mct {
            s.push_str(" nomct");
        }
        s
    }

    /// A small image cannot take every decomposition: at most log2(shorter side) of them.
    fn resolutions_for(self, shape: Shape) -> u32 {
        self.resolutions.min(u16::min(shape.width, shape.height).ilog2() + 1)
    }
}

const VARIANTS: [Options; 5] = [
    Options::DEFAULT,
    Options {
        resolutions: 3,
        ..Options::DEFAULT
    },
    Options {
        codeblock: 32,
        ..Options::DEFAULT
    },
    Options {
        rpcl: true,
        ..Options::DEFAULT
    },
    Options {
        mct: false,
        ..Options::DEFAULT
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Impl {
    Openjp2,
    OpenjpegC,
}

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = vec![Box::new(ImagiaEncoder {
        name: "imagia j2k r6 cb64".into(),
        how: imagia::Encode::JPEG2000_DEFAULT,
        format: Format::Jpeg2000,
        ts: TS,
        backend: BACKEND,
        supports: gray_or_rgb,
    })];
    let imps: &[Impl] = if cfg!(feature = "c-reference") {
        &[Impl::Openjp2, Impl::OpenjpegC]
    } else {
        &[Impl::Openjp2]
    };
    for &imp in imps {
        for options in VARIANTS {
            // imagia is openjp2 with the default options
            if imp == Impl::Openjp2 && options == Options::DEFAULT {
                continue;
            }
            all.push(Box::new(J2k {
                imp,
                options,
                color: false,
            }));
            all.push(Box::new(J2k {
                imp,
                options,
                color: true,
            }));
        }
    }
    all.retain(|e| !e.name().ends_with("#skip"));
    all
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = vec![
        Box::new(ImagiaDecoder {
            format: Format::Jpeg2000,
            backend: BACKEND,
        }),
        Box::new(HayroDecoder),
    ];
    #[cfg(feature = "c-reference")]
    all.push(Box::new(OpenjpegDecoder {
        format: Format::Jpeg2000,
    }));
    all
}

struct J2k {
    imp: Impl,
    options: Options,
    color: bool,
}

impl Encoder for J2k {
    fn name(&self) -> String {
        let imp = match self.imp {
            Impl::Openjp2 => "openjp2",
            Impl::OpenjpegC => "openjpeg-c",
        };
        // MCT only exists for colour; the gray "nomct" variant would duplicate the default.
        let skip = !self.color && !self.options.mct;
        format!(
            "{imp} {}{}",
            self.options.label(self.color),
            if skip { "#skip" } else { "" }
        )
    }
    fn format(&self) -> Format {
        Format::Jpeg2000
    }
    fn transfer_syntax(&self) -> &'static str {
        TS
    }
    fn library(&self) -> Library {
        match self.imp {
            Impl::Openjp2 => OPENJP2,
            Impl::OpenjpegC => OPENJPEG,
        }
    }
    fn supports(&self, shape: Shape) -> bool {
        shape.bits >= 2 && gray(shape) != self.color
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        match self.imp {
            Impl::Openjp2 => encode_openjp2(image, self.options),
            #[cfg(feature = "c-reference")]
            Impl::OpenjpegC => encode_openjpeg(image, self.options),
            #[cfg(not(feature = "c-reference"))]
            Impl::OpenjpegC => unreachable!("OpenJPEG needs the c-reference feature"),
        }
    }
}

fn encode_openjp2(image: &Image, options: Options) -> Result<Vec<u8>> {
    let s = image.shape;
    let (w, h, prec) = (u32::from(s.width), u32::from(s.height), u32::from(s.bits));
    let mut core = CoreImage::new();
    core.x1 = w;
    core.y1 = h;
    core.numcomps = s.components() as u32;
    core.color_space = if gray(s) { ColorSpace::Gray } else { ColorSpace::Srgb };
    core.comps = image
        .planes()
        .into_iter()
        .map(|plane| CoreImageComp {
            dx: 1,
            dy: 1,
            w,
            h,
            x0: 0,
            y0: 0,
            prec,
            bpp: prec,
            sgnd: 0,
            resno_decoded: 0,
            factor: 0,
            alpha: 0,
            data: plane.into_iter().map(i32::from).collect(),
        })
        .collect();
    let mut params = EncodeParameters::new()
        .num_resolutions(options.resolutions_for(s))
        .irreversible(false)
        .num_layers(1)
        .codeblock_width(options.codeblock)
        .codeblock_height(options.codeblock);
    if options.rpcl {
        params = params.progression_order(ProgressionOrder::Rpcl);
    }
    params.low_level().tcp_mct = i8::from(!gray(s) && options.mct);
    J2kImage::from_core_image(core)
        .encode(params)
        .map_err(|e| BenchError::codec("openjp2", &e))
}

struct Openjp2Decoder {
    format: Format,
}

impl Decoder for Openjp2Decoder {
    fn name(&self) -> String {
        "openjp2".into()
    }
    fn format(&self) -> Format {
        self.format
    }
    fn library(&self) -> Library {
        OPENJP2
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let image = J2kImage::from_bytes_with(stream, DecodeParameters::new().strict(true))
            .map_err(|e| BenchError::codec("openjp2", &e))?;
        let planes = image
            .components()
            .iter()
            .map(|c| {
                ensure!(
                    c.sgnd == 0 && c.prec == u32::from(shape.bits),
                    "component prec {} sgnd {}",
                    c.prec,
                    c.sgnd
                );
                let data = c.data().ok_or(BenchError::Missing("no samples"))?;
                data.iter()
                    .map(|&v| u16::try_from(v).map_err(|_| BenchError::Invalid(format!("sample {v}"))))
                    .collect()
            })
            .collect::<Result<Vec<Vec<u16>>>>()?;
        Image::from_planes(shape, &planes)
    }
}

struct HayroDecoder;

impl Decoder for HayroDecoder {
    fn name(&self) -> String {
        "hayro-jpeg2000".into()
    }
    fn format(&self) -> Format {
        Format::Jpeg2000
    }
    fn library(&self) -> Library {
        HAYRO
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let settings = hayro_jpeg2000::DecodeSettings {
            strict: true,
            ..Default::default()
        };
        let image = hayro_jpeg2000::Image::new(stream, &settings).map_err(|e| BenchError::codec_debug("hayro", &e))?;
        let mut ctx = hayro_jpeg2000::DecoderContext::default();
        let decoded = image
            .decode(&mut ctx)
            .map_err(|e| BenchError::codec_debug("hayro", &e))?;
        let planes = decoded
            .components()
            .iter()
            .map(|c| c.samples().iter().map(|&v| v.round() as u16).collect())
            .collect::<Vec<Vec<u16>>>();
        Image::from_planes(shape, &planes)
    }
}

// ---- OpenJPEG (C) through openjpeg-sys ----

#[cfg(feature = "c-reference")]
struct WriteBuffer(Vec<u8>);

#[cfg(feature = "c-reference")]
struct ReadBuffer<'a> {
    data: &'a [u8],
    at: usize,
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn write_fn(buffer: *mut c_void, n: usize, user: *mut c_void) -> usize {
    // SAFETY: OpenJPEG passes back the WriteBuffer set as user data and a buffer of n bytes.
    let out = unsafe { &mut *user.cast::<WriteBuffer>() };
    out.0
        .extend_from_slice(unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), n) });
    n
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn write_skip_fn(n: i64, user: *mut c_void) -> i64 {
    // SAFETY: see write_fn.
    let out = unsafe { &mut *user.cast::<WriteBuffer>() };
    out.0.resize(out.0.len() + n as usize, 0);
    n
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn write_seek_fn(_n: i64, _user: *mut c_void) -> i32 {
    0
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn read_fn(buffer: *mut c_void, n: usize, user: *mut c_void) -> usize {
    // SAFETY: OpenJPEG passes back the ReadBuffer set as user data and room for n bytes.
    let src = unsafe { &mut *user.cast::<ReadBuffer<'_>>() };
    let left = src.data.len() - src.at;
    if left == 0 {
        return usize::MAX;
    }
    let k = n.min(left);
    unsafe { std::ptr::copy_nonoverlapping(src.data.as_ptr().add(src.at), buffer.cast::<u8>(), k) };
    src.at += k;
    k
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn read_skip_fn(n: i64, user: *mut c_void) -> i64 {
    // SAFETY: see read_fn.
    let src = unsafe { &mut *user.cast::<ReadBuffer<'_>>() };
    let k = (n.max(0) as usize).min(src.data.len() - src.at);
    src.at += k;
    k as i64
}

#[cfg(feature = "c-reference")]
unsafe extern "C" fn read_seek_fn(n: i64, user: *mut c_void) -> i32 {
    // SAFETY: see read_fn.
    let src = unsafe { &mut *user.cast::<ReadBuffer<'_>>() };
    if n < 0 || n as usize > src.data.len() {
        return 0;
    }
    src.at = n as usize;
    1
}

#[cfg(feature = "c-reference")]
struct Guard {
    codec: *mut opj::opj_codec_t,
    stream: *mut opj::opj_stream_t,
    image: *mut opj::opj_image_t,
}

#[cfg(feature = "c-reference")]
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or owned by this guard.
        unsafe {
            if !self.stream.is_null() {
                opj::opj_stream_destroy(self.stream);
            }
            if !self.codec.is_null() {
                opj::opj_destroy_codec(self.codec);
            }
            if !self.image.is_null() {
                opj::opj_image_destroy(self.image);
            }
        }
    }
}

#[cfg(feature = "c-reference")]
fn encode_openjpeg(image: &Image, options: Options) -> Result<Vec<u8>> {
    let s = image.shape;
    let (w, h) = (u32::from(s.width), u32::from(s.height));
    let mut out = WriteBuffer(Vec::with_capacity(image.samples.len()));
    // SAFETY: standard OpenJPEG encode sequence; every object is released by the guard.
    unsafe {
        let mut params: opj::opj_cparameters_t = std::mem::zeroed();
        opj::opj_set_default_encoder_parameters(&raw mut params);
        params.numresolution = options.resolutions_for(s) as i32;
        params.cblockw_init = options.codeblock as i32;
        params.cblockh_init = options.codeblock as i32;
        params.prog_order = if options.rpcl {
            opj::PROG_ORDER::OPJ_RPCL
        } else {
            opj::PROG_ORDER::OPJ_LRCP
        };
        params.tcp_numlayers = 1;
        params.tcp_rates[0] = 0.0;
        params.cp_disto_alloc = 1;
        params.irreversible = 0;
        params.tcp_mct = u8::from(!gray(s) && options.mct) as _;
        let comps = s.components();
        let mut cmpt: Vec<opj::opj_image_cmptparm_t> = (0..comps)
            .map(|_| {
                let mut c: opj::opj_image_cmptparm_t = std::mem::zeroed();
                c.dx = 1;
                c.dy = 1;
                c.w = w;
                c.h = h;
                c.prec = u32::from(s.bits);
                c.sgnd = 0;
                c
            })
            .collect();
        let space = if gray(s) {
            opj::COLOR_SPACE::OPJ_CLRSPC_GRAY
        } else {
            opj::COLOR_SPACE::OPJ_CLRSPC_SRGB
        };
        let mut g = Guard {
            codec: std::ptr::null_mut(),
            stream: std::ptr::null_mut(),
            image: std::ptr::null_mut(),
        };
        g.image = opj::opj_image_create(comps as u32, cmpt.as_mut_ptr(), space);
        ensure!(!g.image.is_null(), "opj_image_create");
        let img = &mut *g.image;
        img.x1 = w;
        img.y1 = h;
        let planes = image.planes();
        for (k, plane) in planes.iter().enumerate() {
            let comp = &mut *img.comps.add(k);
            let data = std::slice::from_raw_parts_mut(comp.data, plane.len());
            for (d, &v) in data.iter_mut().zip(plane) {
                *d = i32::from(v);
            }
        }
        g.codec = opj::opj_create_compress(opj::CODEC_FORMAT::OPJ_CODEC_J2K);
        ensure!(!g.codec.is_null(), "opj_create_compress");
        ensure!(
            opj::opj_setup_encoder(g.codec, &raw mut params, g.image) != 0,
            "opj_setup_encoder"
        );
        g.stream = opj::opj_stream_create(1 << 20, 0);
        opj::opj_stream_set_user_data(g.stream, (&raw mut out).cast(), None);
        opj::opj_stream_set_write_function(g.stream, Some(write_fn));
        opj::opj_stream_set_skip_function(g.stream, Some(write_skip_fn));
        opj::opj_stream_set_seek_function(g.stream, Some(write_seek_fn));
        ensure!(
            opj::opj_start_compress(g.codec, g.image, g.stream) != 0,
            "opj_start_compress"
        );
        ensure!(opj::opj_encode(g.codec, g.stream) != 0, "opj_encode");
        ensure!(opj::opj_end_compress(g.codec, g.stream) != 0, "opj_end_compress");
    }
    Ok(out.0)
}

#[cfg(feature = "c-reference")]
pub fn decode_openjpeg(stream: &[u8], shape: Shape) -> Result<Image> {
    let mut src = ReadBuffer { data: stream, at: 0 };
    // SAFETY: standard OpenJPEG decode sequence; every object is released by the guard.
    unsafe {
        let mut g = Guard {
            codec: std::ptr::null_mut(),
            stream: std::ptr::null_mut(),
            image: std::ptr::null_mut(),
        };
        g.codec = opj::opj_create_decompress(opj::CODEC_FORMAT::OPJ_CODEC_J2K);
        let mut params: opj::opj_dparameters_t = std::mem::zeroed();
        opj::opj_set_default_decoder_parameters(&raw mut params);
        ensure!(
            opj::opj_setup_decoder(g.codec, &raw mut params) != 0,
            "opj_setup_decoder"
        );
        opj::opj_decoder_set_strict_mode(g.codec, 1);
        g.stream = opj::opj_stream_create(1 << 20, 1);
        opj::opj_stream_set_user_data(g.stream, (&raw mut src).cast(), None);
        opj::opj_stream_set_user_data_length(g.stream, stream.len() as u64);
        opj::opj_stream_set_read_function(g.stream, Some(read_fn));
        opj::opj_stream_set_skip_function(g.stream, Some(read_skip_fn));
        opj::opj_stream_set_seek_function(g.stream, Some(read_seek_fn));
        ensure!(
            opj::opj_read_header(g.stream, g.codec, &raw mut g.image) != 0,
            "opj_read_header"
        );
        ensure!(opj::opj_decode(g.codec, g.stream, g.image) != 0, "opj_decode");
        ensure!(opj::opj_end_decompress(g.codec, g.stream) != 0, "opj_end_decompress");
        let img = &*g.image;
        ensure!(
            img.numcomps as usize == shape.components(),
            "{} components",
            img.numcomps
        );
        let mut planes = Vec::new();
        for k in 0..img.numcomps as usize {
            let comp = &*img.comps.add(k);
            ensure!(
                comp.prec == u32::from(shape.bits) && comp.sgnd == 0,
                "prec {} sgnd {}",
                comp.prec,
                comp.sgnd
            );
            ensure!(
                comp.w == u32::from(shape.width) && comp.h == u32::from(shape.height),
                "dimensions"
            );
            if comp.data.is_null() {
                bail!("no data");
            }
            let data = std::slice::from_raw_parts(comp.data, shape.pixels());
            planes.push(
                data.iter()
                    .map(|&v| u16::try_from(v).ok_or(BenchError::Missing("sample")))
                    .collect::<Result<Vec<u16>>>()?,
            );
        }
        Image::from_planes(shape, &planes)
    }
}

#[cfg(feature = "c-reference")]
pub struct OpenjpegDecoder {
    pub format: Format,
}

#[cfg(feature = "c-reference")]
impl Decoder for OpenjpegDecoder {
    fn name(&self) -> String {
        "openjpeg-c".into()
    }
    fn format(&self) -> Format {
        self.format
    }
    fn library(&self) -> Library {
        OPENJPEG
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        decode_openjpeg(stream, shape)
    }
}

pub fn openjp2_decoder(format: Format) -> Box<dyn Decoder> {
    Box::new(Openjp2Decoder { format })
}
