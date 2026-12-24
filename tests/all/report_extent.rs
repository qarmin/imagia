//! The extent of `Decode::run_report` of cut files: the rows it counts as read really equal the original rows (for lossy formats the rows of the whole file's decode), and a longer cut never reads fewer of them.
#![cfg(feature = "common")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{ColorType, Decode, Encode, Format, Image, Verdict};

const WIDTH: u32 = 61;
const HEIGHT: u32 = 37;
const CUTS: usize = 100;

fn picture() -> Image {
    let mut state = 7_u32;
    let data: Vec<u8> = (0..WIDTH * HEIGHT * 3)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as u8
        })
        .collect();
    Image::from_u8(WIDTH, HEIGHT, ColorType::Rgb, data).unwrap()
}

/// Compressible content: a macroblock or a pixel row costs only a few bytes, so a cut is noticed many of them later.
fn smooth_picture() -> Image {
    let data: Vec<u8> = (0..WIDTH * HEIGHT)
        .flat_map(|i| {
            let (x, y) = (i % WIDTH, i / WIDTH);
            [(x * 4) as u8, (y * 6) as u8, ((x + y) * 2) as u8]
        })
        .collect();
    Image::from_u8(WIDTH, HEIGHT, ColorType::Rgb, data).unwrap()
}

fn check(name: &str, format: Format, encode: Encode) {
    for (kind, source) in [("noise", picture()), ("smooth", smooth_picture())] {
        let bytes = source.encode(encode).unwrap();
        check_against(&format!("{name} {kind}"), format, &bytes, &source);
    }
}

/// Lossy files are compared with the decode of the whole file: the rows counted as read must equal it.
fn check_lossy(name: &str, format: Format, encode: Encode) {
    for (kind, source) in [("noise", picture()), ("smooth", smooth_picture())] {
        let bytes = source.encode(encode).unwrap();
        let whole = Decode::new(&bytes).format(format).run().unwrap();
        check_against(&format!("{name} {kind}"), format, &bytes, &whole);
    }
}

fn check_against(name: &str, format: Format, bytes: &[u8], source: &Image) {
    let row_len = WIDTH as usize * 3;
    let mut previous = 0;
    let mut partly_read = 0;
    for k in 1..CUTS {
        let cut = &bytes[..bytes.len() * k / CUTS];
        let report = Decode::new(cut).format(format).run_report();
        let Some(extent) = report.extent else {
            continue;
        };
        assert_eq!(report.verdict, Verdict::Partial, "{name} {k}/{CUTS}");
        assert_eq!(extent.total_rows, HEIGHT as usize, "{name} {k}/{CUTS}");
        assert!(extent.valid_rows <= extent.total_rows, "{name} {k}/{CUTS}: {extent:?}");
        assert!(
            extent.valid_rows >= previous,
            "{name} {k}/{CUTS}: {extent:?} after {previous}"
        );
        previous = extent.valid_rows;
        partly_read += usize::from((1..extent.total_rows).contains(&extent.valid_rows));
        let image = report.image.unwrap();
        let (a, b) = (image.as_u8().unwrap(), source.as_u8().unwrap());
        let rows = a.chunks(row_len).zip(b.chunks(row_len));
        let equal = if extent.bottom_up {
            rows.rev().take_while(|(x, y)| x == y).count()
        } else {
            rows.take_while(|(x, y)| x == y).count()
        };
        assert!(
            equal >= extent.valid_rows,
            "{name} {k}/{CUTS}: {extent:?} but only {equal} rows equal"
        );
    }
    assert!(partly_read > 0, "{name}: no cut gave a part of the rows");
}

#[cfg(feature = "png")]
#[test]
fn png() {
    check("png", Format::Png, Encode::Png);
}

#[cfg(feature = "qoi")]
#[test]
fn qoi() {
    check("qoi", Format::Qoi, Encode::Qoi);
}

#[cfg(feature = "pnm")]
#[test]
fn pnm() {
    check("pnm", Format::Pnm, Encode::Pnm);
}

#[cfg(feature = "tga")]
#[test]
fn tga() {
    check("tga", Format::Tga, Encode::Tga);
    check("tga rle", Format::Tga, Encode::TgaRle);
}

#[cfg(feature = "bmp")]
#[test]
fn bmp() {
    check("bmp", Format::Bmp, Encode::Bmp);
}

#[cfg(feature = "webp")]
#[test]
fn webp_lossless() {
    check("webp", Format::Webp, Encode::Webp);
}

#[cfg(feature = "dds")]
#[test]
fn dds() {
    check("dds", Format::Dds, Encode::Dds);
}

#[cfg(feature = "psd")]
#[test]
fn psd() {
    check("psd", Format::Psd, Encode::Psd);
}

#[cfg(feature = "tiff")]
#[test]
fn tiff() {
    check("tiff", Format::Tiff, Encode::Tiff);
    check(
        "tiff tiles",
        Format::Tiff,
        Encode::TiffTiled {
            compression: imagia::TiffCompression::None,
            tile: 16,
        },
    );
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_lossy() {
    check_lossy("jpeg", Format::Jpeg, Encode::JPEG_DEFAULT);
    check_lossy(
        "jpeg restart",
        Format::Jpeg,
        Encode::JpegRestart {
            quality: 90,
            subsampling: imagia::Subsampling::S420,
            interval: 2,
            optimize: false,
        },
    );
}

#[cfg(feature = "webp")]
#[test]
fn webp_lossy() {
    check_lossy("webp lossy", Format::Webp, Encode::WebpLossy { quality: 80 });
}

#[cfg(feature = "jpeg-ls")]
#[test]
fn jpeg_ls() {
    check("jpeg-ls", Format::JpegLs, Encode::JpegLs);
}

#[cfg(feature = "jpeg-lossless")]
#[test]
fn jpeg_lossless() {
    check("jpeg lossless", Format::JpegLossless, Encode::JPEG_LOSSLESS_SV1);
}

#[cfg(feature = "jpeg2000")]
#[test]
fn jpeg2000_lossy() {
    let tiled = Encode::Jpeg2000LossyTiled {
        quality: 80,
        resolutions: 3,
        codeblock: 32,
        tile: 16,
        parts: 1,
    };
    check_lossy("jpeg2000 tiles", Format::Jpeg2000, tiled);
}

/// `ImageMagick` pads the rows of 8-bit samples but declares the file size without the padding.
#[cfg(feature = "dpx")]
#[test]
fn dpx_of_imagemagick() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus/dpx/src00-61x37-rgb8.dpx");
    let bytes = std::fs::read(path).unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    check_against("dpx", Format::Dpx, &bytes, &whole);
}
