//! `Encode::Jpeg2000Size` and `Encode::Htj2kSize` pick the best quality that fits the given size.
#![cfg(any(feature = "jpeg2000", feature = "htj2k"))]
#![allow(clippy::unwrap_used)]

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

#[cfg(feature = "htj2k")]
#[test]
fn htj2k_fits_the_size() {
    check(|max_bytes| Encode::Htj2kSize {
        max_bytes,
        decompositions: 4,
    });
}
