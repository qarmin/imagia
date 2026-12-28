//! `Encode::Jpeg2000Size` and `Encode::Htj2kSize` pick the best quality that fits the given size.
#![cfg(any(feature = "jpeg2000", feature = "htj2k"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{ColorType, Encode, Image, decode};

fn picture() -> Image {
    let (w, h) = (96_u32, 64_u32);
    let mut state = 99_u32;
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for k in 0..3_u32 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                samples.push(((x * 2 + y + k * 30 + (state >> 28)) % 256) as u8);
            }
        }
    }
    Image::from_u8(w, h, ColorType::Rgb, samples).unwrap()
}

fn mean_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    a.iter().zip(b).map(|(x, y)| f64::from(x.abs_diff(*y))).sum::<f64>() / a.len() as f64
}

#[cfg(feature = "jpeg2000")]
fn squared_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(x.abs_diff(*y)).powi(2))
        .sum::<f64>()
        / a.len() as f64
}

fn check(make: impl Fn(u64) -> Encode) {
    let image = picture();
    let big = image.encode(make(u64::MAX)).unwrap();
    let small = image.encode(make(big.len() as u64 / 3)).unwrap();
    assert!(
        small.len() as u64 <= big.len() as u64 / 3,
        "{} vs {}",
        small.len(),
        big.len()
    );
    assert!(
        small.len() as u64 > big.len() as u64 / 6,
        "the budget is used: {} of {}",
        small.len(),
        big.len() / 3
    );
    assert!(mean_error(&decode(&small).unwrap(), &image) >= mean_error(&decode(&big).unwrap(), &image));
    image.encode(make(10)).unwrap_err();
}

#[cfg(feature = "jpeg2000")]
#[test]
fn jpeg2000_fits_the_size() {
    check(|max_bytes| Encode::Jpeg2000Size {
        max_bytes,
        resolutions: 5,
        codeblock: 64,
    });
}

/// Two independent ways to the same trade of size against error: quantiser steps weighted by the gain of the bands (fixed quality), and coding passes chosen by the measured error per byte (target size).
#[cfg(feature = "jpeg2000")]
#[test]
fn jpeg2000_target_size_and_fixed_quality_agree_on_the_error() {
    let rgb = picture();
    for image in [rgb.to_color(ColorType::Gray), rgb] {
        for quality in [20, 50, 80] {
            let fixed = image
                .encode(Encode::Jpeg2000Lossy {
                    quality,
                    resolutions: 5,
                    codeblock: 16,
                })
                .unwrap();
            let sized = image
                .encode(Encode::Jpeg2000Size {
                    max_bytes: fixed.len() as u64,
                    resolutions: 5,
                    codeblock: 16,
                })
                .unwrap();
            assert!(sized.len() <= fixed.len() && sized.len() * 100 >= fixed.len() * 95);
            let error = |stream: &[u8]| squared_error(&decode(stream).unwrap(), &image);
            let ratio = error(&sized) / error(&fixed);
            assert!((0.8..1.1).contains(&ratio), "quality {quality}: {ratio}");
        }
    }
}

#[cfg(feature = "jpeg2000")]
#[test]
fn jpeg2000_target_size_is_as_good_as_openjpeg() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/target_size");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture();
    let source = dir.join("source.ppm");
    std::fs::write(&source, image.encode(Encode::Pnm).unwrap()).unwrap();
    for ratio in [30, 12, 5] {
        let theirs = dir.join(format!("openjpeg_{ratio}.j2k"));
        let Ok(run) = crate::external::command("opj_compress")
            .arg("-i")
            .arg(&source)
            .arg("-o")
            .arg(&theirs)
            .args(["-I", "-n", "5", "-r", &ratio.to_string()])
            .output()
        else {
            eprintln!("opj_compress not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        let theirs = std::fs::read(theirs).unwrap();
        let ours = image
            .encode(Encode::Jpeg2000Size {
                max_bytes: theirs.len() as u64,
                resolutions: 5,
                codeblock: 64,
            })
            .unwrap();
        let error = |stream: &[u8]| squared_error(&decode(stream).unwrap(), &image);
        assert!(
            error(&ours) <= error(&theirs) * 1.05,
            "1:{ratio}: {} against {}",
            error(&ours),
            error(&theirs)
        );
    }
}

#[cfg(feature = "htj2k")]
#[test]
fn htj2k_fits_the_size() {
    check(|max_bytes| Encode::Htj2kSize {
        max_bytes,
        decompositions: 4,
    });
}
