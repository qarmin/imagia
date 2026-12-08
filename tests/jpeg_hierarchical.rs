//! Hierarchical JPEG (T.81 annex J). The files in `tests/data/jpeg_hierarchical/` were written by Thomas Richter's
//! libjpeg (`jpeg -y 2`, `-y 0`, `-p -y 2` with `-a`, `-v`, `-c`), the `.pnm` next to each is that tool's decode.
//! It keeps fractional bits through the J.1.1.2 upsampling where the standard truncates after each direction, so the
//! samples interpolated both ways may come out one higher there; DCT frames also differ by its IDCT.
#![cfg(all(feature = "jpeg", feature = "jpeg-lossless"))]
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use imgalifier::Decode;

fn read(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/jpeg_hierarchical")
            .join(name),
    )
    .unwrap()
}

/// Width, height, channels and samples of a binary P5 or P6 file.
fn pnm(name: &str) -> (usize, usize, usize, Vec<u16>) {
    let data = read(name);
    let mut fields = data.splitn(5, u8::is_ascii_whitespace);
    let channels = if fields.next().unwrap() == b"P6" { 3 } else { 1 };
    let mut number = || {
        std::str::from_utf8(fields.next().unwrap())
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let (w, h, max) = (number(), number(), number());
    let bytes = if max > 255 { 2 } else { 1 };
    let body = &data[data.len() - w * h * channels * bytes..];
    let samples = if bytes == 2 {
        body.as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)).collect()
    } else {
        body.iter().map(|&b| u16::from(b)).collect()
    };
    (w, h, channels, samples)
}

#[test]
fn hierarchical_files_match_the_reference_decoder() {
    for (name, tolerance, lossless) in [
        ("dct_gray8", 4, false),
        ("dct_gray12", 4, false),
        ("dct_rgb8_arith", 4, false),
        ("dct_rgb8_progressive", 4, false),
        ("dct_lossless_final", 1, false),
        ("lossless_gray8", 1, true),
        ("lossless_rgb8_arith", 1, true),
    ] {
        let image = Decode::new(&read(&format!("{name}.jpg"))).run().unwrap();
        let (w, h, channels, reference) = pnm(&format!("{name}.pnm"));
        assert_eq!(
            (image.width() as usize, image.height() as usize, image.channels()),
            (w, h, channels),
            "{name}"
        );
        for (i, (&ours, &theirs)) in image.samples_u16().iter().zip(&reference).enumerate() {
            let diff = ours.abs_diff(theirs);
            assert!(diff <= tolerance, "{name}: sample {i} is {ours}, reference {theirs}");
            if lossless && diff != 0 {
                let (x, y) = (i / channels % w, i / channels / w);
                assert!(
                    x % 2 == 1 && y % 2 == 1,
                    "{name}: {x},{y} differs but is not interpolated both ways"
                );
            }
        }
    }
}
