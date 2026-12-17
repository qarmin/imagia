//! The extent of `Decode::run_report` of cut files: the rows it counts as read really equal the original rows, and a longer cut never reads fewer of them.
#![cfg(feature = "common")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{ColorType, Decode, Encode, Format, Image, Verdict};

const WIDTH: u32 = 61;
const HEIGHT: u32 = 37;
const CUTS: usize = 20;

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

fn check(name: &str, format: Format, encode: Encode) {
    let source = picture();
    let bytes = source.encode(encode).unwrap();
    let row_len = WIDTH as usize * 3;
    let mut previous = 0;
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
        let image = report.image.unwrap();
        let (a, b) = (image.as_u8().unwrap(), source.as_u8().unwrap());
        let equal = a
            .chunks(row_len)
            .zip(b.chunks(row_len))
            .take_while(|(x, y)| x == y)
            .count();
        assert!(
            equal >= extent.valid_rows,
            "{name} {k}/{CUTS}: {extent:?} but only {equal} rows equal"
        );
    }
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
