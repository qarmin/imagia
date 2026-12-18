//! Lossy JPEG XL encoder: quality against the source and agreement with `djxl` (skipped without the tool).
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::process::Command;

use imagia::{ColorType, Decode, Encode, Image};

fn picture(w: usize, h: usize) -> Image {
    let mut data = Vec::with_capacity(w * h * 3);
    let mut seed = 12345u32;
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 24) as f32 - 128.0) * if (x / 40 + y / 40) % 2 == 0 { 0.02 } else { 0.4 };
            let edge = if x > w / 2 { 60.0 } else { 0.0 };
            for c in 0..3 {
                let base = 90.0 + 70.0 * ((x as f32 * 0.05 + c as f32).sin() * (y as f32 * 0.04).cos()) + edge;
                data.push((base + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap()
}

fn psnr(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    assert_eq!(a.len(), b.len());
    let mse = a
        .iter()
        .zip(&b)
        .map(|(&p, &q)| (f64::from(p) - f64::from(q)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn quality_orders_the_error_and_the_size() {
    for (w, h) in [(203usize, 141usize), (64, 64), (9, 7)] {
        let image = picture(w, h);
        let mut previous = (0.0f64, 0usize);
        for quality in [30u8, 60, 90] {
            let bytes = image.encode(Encode::JxlLossy { quality }).unwrap();
            let decoded = Decode::new(&bytes).run().unwrap();
            let p = psnr(&image, &decoded);
            assert!(p >= previous.0 - 0.5, "{w}x{h} q{quality}: {p} after {}", previous.0);
            assert!(bytes.len() >= previous.1, "{w}x{h} q{quality}: size shrank");
            if w > 100 {
                assert!(
                    p > [27.0, 31.0, 36.0][usize::from(quality / 30 - 1)],
                    "{w}x{h} q{quality}: {p}"
                );
            }
            previous = (p, bytes.len());
        }
    }
}

#[test]
fn djxl_agrees_with_our_decoder() {
    if Command::new("djxl").arg("--version").output().is_err() {
        eprintln!("djxl is missing, skipped");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_lossy");
    std::fs::create_dir_all(&dir).unwrap();
    for (w, h) in [(203usize, 141usize), (300, 20), (17, 300)] {
        let image = picture(w, h);
        let bytes = image.encode(Encode::JxlLossy { quality: 75 }).unwrap();
        let (jxl, png) = (dir.join(format!("{w}x{h}.jxl")), dir.join(format!("{w}x{h}.png")));
        std::fs::write(&jxl, &bytes).unwrap();
        let status = Command::new("djxl")
            .arg(&jxl)
            .arg(&png)
            .arg("--quiet")
            .status()
            .unwrap();
        assert!(status.success(), "{w}x{h}: djxl failed");
        let theirs = Decode::new(&std::fs::read(&png).unwrap()).run().unwrap();
        let ours = Decode::new(&bytes).run().unwrap();
        let p = psnr(&ours, &theirs);
        assert!(p > 45.0, "{w}x{h}: PSNR between the decoders {p}");
    }
}
