#![cfg_attr(not(feature = "c-reference"), allow(dead_code, unused_imports))]

#[cfg(feature = "c-reference")]
use turbojpeg_sys as tj;

#[cfg(feature = "c-reference")]
use super::gray;
use super::{
    Decoder, Encoder, Format, Lang, Library,
    imagia::{ImagiaDecoder, ImagiaEncoder, gray_or_rgb},
};
#[cfg(feature = "c-reference")]
use crate::error::{BenchError, bail};
#[cfg(feature = "c-reference")]
use crate::image::Photometric;
use crate::{
    error::{BenchError, Result, ensure},
    image::{Image, Shape},
};

pub const TS_SV1: &str = "1.2.840.10008.1.2.4.70";
pub const TS_PROCESS14: &str = "1.2.840.10008.1.2.4.57";

pub fn transfer_syntax(predictor: u8) -> &'static str {
    if predictor == 1 { TS_SV1 } else { TS_PROCESS14 }
}

const TURBO: Library = Library {
    name: "libjpeg-turbo",
    version: "3.1 (turbojpeg-sys 1.2)",
    lang: Lang::C,
    safe: false,
};
const ZUNE: Library = Library {
    name: "zune-jpeg (git 8e90e5c)",
    version: "0.5.16-rc4",
    lang: Lang::Rust,
    safe: false,
};
const BACKEND: &str = "imagia (port of libjpeg-turbo)";

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    let mut all: Vec<Box<dyn Encoder>> = (1..=7)
        .map(|predictor| {
            Box::new(ImagiaEncoder {
                name: format!("imagia sv{predictor}"),
                how: imagia::Encode::JpegLossless { predictor },
                format: Format::JpegLossless,
                ts: transfer_syntax(predictor),
                backend: BACKEND,
                supports: gray_or_rgb,
            }) as Box<dyn Encoder>
        })
        .collect();
    #[cfg(feature = "c-reference")]
    all.extend((1..=7).map(|predictor| Box::new(Turbo { predictor }) as Box<dyn Encoder>));
    all
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    let mut all: Vec<Box<dyn Decoder>> = vec![
        Box::new(ImagiaDecoder {
            format: Format::JpegLossless,
            backend: BACKEND,
        }),
        Box::new(ZuneDecoder),
        Box::new(JpegDecoder),
    ];
    #[cfg(feature = "c-reference")]
    all.push(Box::new(TurboDecoder));
    all
}

const JPEG_DECODER: Library = Library {
    name: "jpeg-decoder",
    version: "0.3.2",
    lang: Lang::Rust,
    safe: false,
};

struct JpegDecoder;

impl Decoder for JpegDecoder {
    fn name(&self) -> String {
        "jpeg-decoder".into()
    }
    fn format(&self) -> Format {
        Format::JpegLossless
    }
    fn library(&self) -> Library {
        JPEG_DECODER
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(stream));
        let pixels = decoder.decode().map_err(|e| BenchError::codec("jpeg-decoder", &e))?;
        let n = shape.samples();
        let samples: Vec<u16> = if pixels.len() == n * 2 {
            pixels
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| u16::from_ne_bytes(p))
                .collect()
        } else {
            ensure!(pixels.len() == n, "{} bytes for {n} samples", pixels.len());
            pixels.into_iter().map(u16::from).collect()
        };
        Image::new(shape, samples)
    }
}

/// zune-jpeg's 8-bit predictive lossless decoding (new upstream), as an alternative to jpeg-decoder.
struct ZuneDecoder;

impl Decoder for ZuneDecoder {
    fn name(&self) -> String {
        "zune-jpeg".into()
    }
    fn format(&self) -> Format {
        Format::JpegLossless
    }
    fn library(&self) -> Library {
        ZUNE
    }
    fn supports(&self, shape: Shape) -> bool {
        shape.bits == 8
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        use zune_core::{colorspace::ColorSpace, options::DecoderOptions};
        let out = if super::gray(shape) {
            ColorSpace::Luma
        } else {
            ColorSpace::RGB
        };
        let options = DecoderOptions::default().jpeg_set_out_colorspace(out);
        let mut d = zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(stream), options);
        let pixels = d.decode().map_err(|e| BenchError::codec_debug("zune-jpeg", &e))?;
        ensure!(pixels.len() == shape.samples(), "{} bytes", pixels.len());
        Image::new(shape, pixels.into_iter().map(u16::from).collect())
    }
}

#[cfg(feature = "c-reference")]
struct Turbo {
    predictor: u8,
}

#[cfg(feature = "c-reference")]
struct Handle(tj::tjhandle);

#[cfg(feature = "c-reference")]
impl Handle {
    fn new(kind: tj::TJINIT) -> Result<Self> {
        // SAFETY: plain constructor, null checked.
        let handle = unsafe { tj::tj3Init(kind as i32) };
        ensure!(!handle.is_null(), "tj3Init failed");
        Ok(Self(handle))
    }

    fn set(&self, param: tj::TJPARAM, value: i32) -> Result<()> {
        // SAFETY: valid handle.
        let rc = unsafe { tj::tj3Set(self.0, param as i32, value) };
        ensure!(rc == 0, "tj3Set({param}, {value}): {}", self.error());
        Ok(())
    }

    fn get(&self, param: tj::TJPARAM) -> i32 {
        // SAFETY: valid handle.
        unsafe { tj::tj3Get(self.0, param as i32) }
    }

    fn error(&self) -> String {
        // SAFETY: tj3GetErrorStr returns a NUL-terminated static or per-handle string.
        unsafe { std::ffi::CStr::from_ptr(tj::tj3GetErrorStr(self.0)) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(feature = "c-reference")]
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: created by tj3Init.
        unsafe { tj::tj3Destroy(self.0) };
    }
}

#[cfg(feature = "c-reference")]
fn pixel_format(photometric: Photometric) -> i32 {
    match photometric {
        Photometric::Monochrome => tj::TJPF_TJPF_GRAY,
        Photometric::Rgb => tj::TJPF_TJPF_RGB,
    }
}

#[cfg(feature = "c-reference")]
impl Encoder for Turbo {
    fn name(&self) -> String {
        format!("libjpeg-turbo sv{}", self.predictor)
    }
    fn format(&self) -> Format {
        Format::JpegLossless
    }
    fn transfer_syntax(&self) -> &'static str {
        transfer_syntax(self.predictor)
    }
    fn library(&self) -> Library {
        TURBO
    }
    fn supports(&self, shape: Shape) -> bool {
        shape.bits >= 2
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        let s = image.shape;
        let h = Handle::new(tj::TJINIT_TJINIT_COMPRESS)?;
        h.set(tj::TJPARAM_TJPARAM_LOSSLESS, 1)?;
        h.set(tj::TJPARAM_TJPARAM_LOSSLESSPSV, i32::from(self.predictor))?;
        h.set(tj::TJPARAM_TJPARAM_LOSSLESSPT, 0)?;
        h.set(tj::TJPARAM_TJPARAM_PRECISION, i32::from(s.bits))?;
        h.set(tj::TJPARAM_TJPARAM_OPTIMIZE, 1)?;
        let subsamp = if gray(s) {
            tj::TJSAMP_TJSAMP_GRAY
        } else {
            tj::TJSAMP_TJSAMP_444
        };
        h.set(tj::TJPARAM_TJPARAM_SUBSAMP, subsamp)?;
        let (w, ht, pf) = (i32::from(s.width), i32::from(s.height), pixel_format(s.photometric));
        let mut buf: *mut u8 = std::ptr::null_mut();
        let mut size: tj::size_t = 0;
        // SAFETY: source buffers hold width*height*components samples of the right type, pitch 0 = packed.
        let rc = unsafe {
            match s.bits {
                ..=8 => {
                    let src = image.u8_samples();
                    tj::tj3Compress8(h.0, src.as_ptr(), w, 0, ht, pf, &raw mut buf, &raw mut size)
                }
                9..=12 => {
                    let src: Vec<i16> = image.samples.iter().map(|&v| v.cast_signed()).collect();
                    tj::tj3Compress12(h.0, src.as_ptr(), w, 0, ht, pf, &raw mut buf, &raw mut size)
                }
                _ => tj::tj3Compress16(h.0, image.samples.as_ptr(), w, 0, ht, pf, &raw mut buf, &raw mut size),
            }
        };
        if rc != 0 {
            let error = h.error();
            // SAFETY: tj3Free accepts null.
            unsafe { tj::tj3Free(buf.cast()) };
            bail!("tj3Compress: {error}");
        }
        // SAFETY: buf holds size bytes allocated by TurboJPEG.
        let out = unsafe { std::slice::from_raw_parts(buf, size as usize) }.to_vec();
        // SAFETY: allocated by TurboJPEG.
        unsafe { tj::tj3Free(buf.cast()) };
        Ok(out)
    }
}

#[cfg(feature = "c-reference")]
struct TurboDecoder;

#[cfg(feature = "c-reference")]
impl Decoder for TurboDecoder {
    fn name(&self) -> String {
        "libjpeg-turbo".into()
    }
    fn format(&self) -> Format {
        Format::JpegLossless
    }
    fn library(&self) -> Library {
        TURBO
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        let h = Handle::new(tj::TJINIT_TJINIT_DECOMPRESS)?;
        // SAFETY: stream is a valid slice.
        let rc = unsafe { tj::tj3DecompressHeader(h.0, stream.as_ptr(), stream.len() as tj::size_t) };
        ensure!(rc == 0, "tj3DecompressHeader: {}", h.error());
        ensure!(h.get(tj::TJPARAM_TJPARAM_LOSSLESS) == 1, "not lossless");
        let precision = h.get(tj::TJPARAM_TJPARAM_PRECISION);
        ensure!(
            precision == i32::from(shape.bits),
            "precision {precision}, expected {}",
            shape.bits
        );
        ensure!(
            h.get(tj::TJPARAM_TJPARAM_JPEGWIDTH) == i32::from(shape.width)
                && h.get(tj::TJPARAM_TJPARAM_JPEGHEIGHT) == i32::from(shape.height),
            "dimensions"
        );
        let pf = pixel_format(shape.photometric);
        let n = shape.samples();
        let samples: Vec<u16>;
        // SAFETY: destination buffers hold the full frame, pitch 0 = packed.
        let rc = unsafe {
            match shape.bits {
                ..=8 => {
                    let mut dst = vec![0_u8; n];
                    let rc = tj::tj3Decompress8(
                        h.0,
                        stream.as_ptr(),
                        stream.len() as tj::size_t,
                        dst.as_mut_ptr(),
                        0,
                        pf,
                    );
                    samples = dst.into_iter().map(u16::from).collect();
                    rc
                }
                9..=12 => {
                    let mut dst = vec![0_i16; n];
                    let rc = tj::tj3Decompress12(
                        h.0,
                        stream.as_ptr(),
                        stream.len() as tj::size_t,
                        dst.as_mut_ptr(),
                        0,
                        pf,
                    );
                    samples = dst.into_iter().map(i16::cast_unsigned).collect();
                    rc
                }
                _ => {
                    let mut dst = vec![0_u16; n];
                    let rc = tj::tj3Decompress16(
                        h.0,
                        stream.as_ptr(),
                        stream.len() as tj::size_t,
                        dst.as_mut_ptr(),
                        0,
                        pf,
                    );
                    samples = dst;
                    rc
                }
            }
        };
        ensure!(rc == 0, "tj3Decompress: {}", h.error());
        Image::new(shape, samples)
    }
}
