//! Reduced-size decoding of streams that only the slow `wide` decoder reads (arithmetic coding, 12 bit, 4:2:0 and 4:2:2).
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{Scale, decode, decode_scaled};

fn mean_abs_diff(a: &imagia::Image, b: &imagia::Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
}

fn box_average(image: &imagia::Image, factor: usize) -> imagia::Image {
    let (w, h, ch) = (image.width() as usize, image.height() as usize, image.channels());
    let (ow, oh) = (w.div_ceil(factor), h.div_ceil(factor));
    let samples = image.samples_u16();
    let mut out = Vec::new();
    for oy in 0..oh {
        for ox in 0..ow {
            for c in 0..ch {
                let (mut sum, mut n) = (0u32, 0u32);
                for y in oy * factor..((oy + 1) * factor).min(h) {
                    for x in ox * factor..((ox + 1) * factor).min(w) {
                        sum += u32::from(samples[(y * w + x) * ch + c]);
                        n += 1;
                    }
                }
                out.push(((sum + n / 2) / n) as u16);
            }
        }
    }
    imagia::Image::from_samples(ow as u32, oh as u32, image.bits(), image.color(), out).unwrap()
}

#[test]
fn reduced_idct_is_close_to_box_averaging_of_the_full_decode() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    let mut checked = 0;
    for name in [
        "src00-61x37-cjpeg-arithmetic-420-restart.jpg",
        "src00-61x37-cjpeg-arithmetic-12bit.jpg",
        "src00-61x37-cjpeg-12bit-422.jpg",
    ] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let full = decode(&bytes).unwrap();
        let max = f64::from(full.max_value());
        for (scale, factor) in [(Scale::Half, 2), (Scale::Quarter, 4), (Scale::Eighth, 8)] {
            let small = decode_scaled(&bytes, scale).unwrap();
            let reference = box_average(&full, factor);
            assert_eq!(
                (small.width(), small.height()),
                (reference.width(), reference.height()),
                "{name}"
            );
            let diff = mean_abs_diff(&small, &reference) / max;
            assert!(diff < 0.05, "{name} {scale:?}: mean difference {diff}");
            checked += 1;
        }
    }
    assert_eq!(checked, 9);
}

#[test]
fn every_eighth_has_the_size_of_libjpeg() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    for name in [
        "src00-61x37-cjpeg-arithmetic-420-restart.jpg",
        "src00-61x37-cjpeg-12bit-422.jpg",
        "src00-61x37-420-q90.jpg",
        "src00-61x37-cjpeg-sampling-1x2-440.jpg",
    ] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        for numerator in 1..=8 {
            let scale = Scale::from_numerator(numerator).unwrap();
            let image = decode_scaled(&bytes, scale).unwrap();
            assert_eq!(
                (image.width(), image.height()),
                (scale.scaled(61), scale.scaled(37)),
                "{name} {numerator}/8"
            );
        }
    }
}
