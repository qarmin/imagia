//! One line per file and operation with a digest of the pixels or bytes, to compare a WebAssembly build with a native
//! one (`just check-wasm`): `corpus_digest <file>...`. On `wasm32-unknown-unknown`, where a program has no arguments
//! and no files, `scripts/check_wasm.mjs` calls `digest_alloc` and `digest_file` instead.

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::fmt::Write as _;

use imagia::{Decode, Encode, Image, Pixels, Subsampling, SvgFonts};

/// More than one, so that a target without threads has to cope with it; the digests of a native build use one thread,
/// because the AV1 encoder cuts the picture into as many tiles as there are threads.
const THREADS: usize = if cfg!(target_family = "wasm") { 4 } else { 1 };
/// Side of the crop that goes through the encoders.
const CROP: u32 = 96;
/// The picture is averaged over this many cells per side, for pictures that may differ by rounding.
const CELLS: usize = 4;

const ENCODERS: &[(&str, Encode)] = &[
    ("png", Encode::Png),
    ("tiff", Encode::Tiff),
    ("webp", Encode::Webp),
    ("jxl", Encode::Jxl),
    ("qoi", Encode::Qoi),
    ("jpeg-ls", Encode::JpegLs),
    (
        "jpeg2000",
        Encode::Jpeg2000 {
            resolutions: 5,
            codeblock: 64,
        },
    ),
    (
        "htj2k",
        Encode::Htj2k {
            decompositions: 5,
            rpcl: false,
        },
    ),
    ("heif", Encode::HeifUncompressed),
    ("exr", Encode::Exr),
    ("dng", Encode::Dng),
    (
        "jpeg",
        Encode::JpegTrellis {
            quality: 85,
            subsampling: Subsampling::S420,
        },
    ),
    ("webp-lossy", Encode::WebpLossy { quality: 80 }),
    ("jxl-lossless-wp", Encode::JxlLosslessWp),
    ("jxl-lossy", Encode::JxlLossy { quality: 80 }),
    (
        "avif",
        Encode::Avif {
            quality: 70,
            speed: 10,
            alpha_quality: 80,
            bits: 8,
        },
    ),
];

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Size, colour type, digest and the mean samples (0 to 255) of a grid of cells.
fn picture(image: &Image) -> String {
    let mut fnv = Fnv::new();
    match image.pixels() {
        Pixels::U8(samples) => fnv.add(samples.iter().copied()),
        Pixels::U16(samples) => fnv.add(samples.iter().flat_map(|s| s.to_le_bytes())),
    }
    let means = match image.pixels() {
        Pixels::U8(samples) => means(image, samples, 1.0),
        Pixels::U16(samples) => means(image, samples, 255.0 / f64::from(image.max_value())),
    };
    let (width, height, color) = (image.width(), image.height(), image.color());
    format!("{width}x{height} {color:?} {:016x} [{means}]", fnv.0)
}

fn means<T: Copy + Into<f64>>(image: &Image, samples: &[T], scale: f64) -> String {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut cells = [(0.0, 0u32); CELLS * CELLS];
    for (n, sample) in samples.iter().enumerate() {
        let pixel = n / image.channels();
        let cell = pixel / width * CELLS / height * CELLS + pixel % width * CELLS / width;
        cells[cell].0 += (*sample).into() * scale;
        cells[cell].1 += 1;
    }
    let mean = |(sum, count): (f64, u32)| format!("{:.2}", sum / f64::from(count.max(1)));
    cells.map(mean).join(" ")
}

/// Without the fonts of the system, which WebAssembly does not have.
fn decode(bytes: &[u8]) -> Decode<'_> {
    Decode::new(bytes).threads(THREADS).svg_fonts(SvgFonts::empty())
}

fn digest(name: &str, bytes: &[u8]) -> String {
    let mut out = String::new();
    let decoded = decode(bytes).run();
    let shown = decoded.as_ref().map_or_else(ToString::to_string, picture);
    let _ = writeln!(out, "{name}\tdecode\t{shown}");
    if let Ok(frames) = decode(bytes).frame_iter() {
        for (n, frame) in frames.enumerate() {
            let shown = frame.map_or_else(
                |e| e.to_string(),
                |f| format!("{} {} ms", picture(&f.image), f.delay_ms),
            );
            let _ = writeln!(out, "{name}\tframe {n}\t{shown}");
        }
    }
    let Ok(image) = decoded else { return out };
    let Ok(crop) = image.crop(0, 0, image.width().min(CROP), image.height().min(CROP)) else {
        return out;
    };
    for (encoder, how) in ENCODERS {
        let shown = match crop.encode_threaded(*how, THREADS) {
            Ok(file) => {
                let mut fnv = Fnv::new();
                fnv.add(file.iter().copied());
                let back = decode(&file).run();
                let back = back.as_ref().map_or_else(ToString::to_string, picture);
                format!("{} bytes {:016x}, read back {back}", file.len(), fnv.0)
            }
            Err(e) => e.to_string(),
        };
        let _ = writeln!(out, "{name}\t{encoder}\t{shown}");
    }
    out
}

fn main() {
    for path in std::env::args().skip(1) {
        match std::fs::read(&path) {
            Ok(bytes) => print!("{}", digest(&path, &bytes)),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod exports {
    /// A buffer of `len` bytes for the caller to fill; [`digest_file`] frees it.
    #[unsafe(no_mangle)]
    pub extern "C" fn digest_alloc(len: usize) -> *mut u8 {
        Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
    }

    /// The lines for the file in the buffer, as UTF-8 at the address in the low half of the result with the length in
    /// the high half; the text stays allocated.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn digest_file(ptr: *mut u8, len: usize) -> u64 {
        // SAFETY: the caller passes a buffer of `digest_alloc` with its length, once
        let bytes = unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(ptr, len)) };
        let text = super::digest("", &bytes).into_bytes().leak();
        (text.len() as u64) << 32 | text.as_ptr() as u64
    }
}
