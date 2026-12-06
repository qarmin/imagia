//! 10-bit AVIF and HEIC decode at 16 bits per sample (made with avifenc and heif-enc; skipped when they are missing).
#![cfg(all(feature = "png", any(feature = "avif", feature = "heif")))]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

use imgalifier::{ColorType, Encode, Image};

fn source() -> (Image, std::path::PathBuf) {
    let (w, h) = (64u32, 48u32);
    let data: Vec<u16> = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| [(x * 1000) as u16, (y * 1300) as u16, ((x + y) * 500) as u16]))
        .collect();
    let image = Image::from_u16(w, h, 16, ColorType::Rgb, data).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/high_bit_depth");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("src.png"), image.encode(Encode::Png).unwrap()).unwrap();
    (image, dir)
}

fn mean_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
}

#[cfg(feature = "avif")]
#[test]
fn ten_bit_avif_keeps_its_precision() {
    let (image, dir) = source();
    let out = dir.join("ten.avif");
    let ok = Command::new("avifenc")
        .args(["-d", "10", "-s", "8", "--min", "0", "--max", "0", "-y", "444"])
        .arg(dir.join("src.png"))
        .arg(&out)
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        return;
    }
    let back = imgalifier::decode(&std::fs::read(out).unwrap()).unwrap();
    assert_eq!((back.bits(), back.width(), back.height()), (16, 64, 48));
    let error = mean_error(&image, &back);
    assert!(error < 100.0, "mean error {error}");
}

#[cfg(feature = "heif")]
#[test]
fn ten_bit_heic_keeps_its_precision() {
    let (image, dir) = source();
    let out = dir.join("ten.heic");
    let ok = Command::new("heif-enc")
        .args(["-b", "10", "-q", "95"])
        .arg(dir.join("src.png"))
        .arg("-o")
        .arg(&out)
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        return;
    }
    let back = imgalifier::decode(&std::fs::read(out).unwrap()).unwrap();
    assert_eq!((back.bits(), back.width(), back.height()), (16, 64, 48));
    let error = mean_error(&image, &back);
    assert!(error < 1500.0, "mean error {error}");
}
