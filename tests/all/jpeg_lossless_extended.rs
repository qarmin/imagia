//! Lossless JPEG beyond libjpeg-turbo: arithmetic coding (SOF11) and subsampled components. The files in
//! `tests/data/jpeg_lossless/` were written by Thomas Richter's libjpeg (`jpeg -p -c [-a] [-s ...] [-z ...]`) from
//! `src.ppm` and `src16.pgm`; the chroma planes of the subsampled files are that tool's own unupsampled output (`-U`).
#![cfg(feature = "jpeg-lossless")]
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use imgalifier::{Decode, Image};

fn read(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/jpeg_lossless")
            .join(name),
    )
    .unwrap()
}

/// Width, height and samples of a binary PNM with one header line per field, as `magick` writes them.
fn pnm(name: &str) -> (usize, usize, Vec<u16>) {
    let data = read(name);
    let mut fields = data.splitn(5, u8::is_ascii_whitespace);
    let _magic = fields.next().unwrap();
    let mut number = || {
        std::str::from_utf8(fields.next().unwrap())
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let (w, h, max) = (number(), number(), number());
    let body = &data[data.len() - w * h * if max > 255 { 2 } else { 1 } * if name.ends_with(".ppm") { 3 } else { 1 }..];
    let samples = if max > 255 {
        body.as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)).collect()
    } else {
        body.iter().map(|&b| u16::from(b)).collect()
    };
    (w, h, samples)
}

fn decode(name: &str) -> Image {
    Decode::new(&read(name)).run().unwrap()
}

#[test]
fn arithmetic_coding_is_lossless() {
    let (w, h, source) = pnm("src.ppm");
    let image = decode("rgb8_arith.jpg");
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    assert_eq!(image.samples_u16(), source);

    let (_, _, source) = pnm("src16.pgm");
    let image = decode("gray16_arith_restart.jpg");
    assert_eq!(image.bits(), 16);
    assert_eq!(image.samples_u16(), source);
}

#[test]
fn subsampled_components_come_out_replicated() {
    let (w, h, source) = pnm("src.ppm");
    for (name, chroma, (sx, sy)) in [
        ("rgb8_420.jpg", "rgb8_420_chroma.raw", (2, 2)),
        ("rgb8_420_arith_restart.jpg", "rgb8_420_chroma.raw", (2, 2)),
        ("rgb8_422.jpg", "rgb8_422_chroma.raw", (2, 1)),
    ] {
        let image = decode(name);
        assert_eq!((image.width() as usize, image.height() as usize), (w, h), "{name}");
        let planes = image.planes();
        let red: Vec<u16> = source.iter().step_by(3).copied().collect();
        assert_eq!(planes[0], red, "{name}: the full-size component is the source");
        let (cw, ch) = (w.div_ceil(sx), h.div_ceil(sy));
        let reference = read(chroma);
        for c in 0..2 {
            for y in 0..h {
                for x in 0..w {
                    let expected = u16::from(reference[c * cw * ch + y / sy * cw + x / sx]);
                    assert_eq!(
                        planes[c + 1][y * w + x],
                        expected,
                        "{name}: component {} at {x},{y}",
                        c + 1
                    );
                }
            }
        }
    }
}
