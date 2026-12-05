//! The own lossy JPEG XL encoder: decoded by the own decoder, jxl-oxide and libjxl (`djxl`) when installed.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

mod jxl_reference;

use imgalifier::{ColorType, Encode, Image, decode};

fn picture(w: u32, h: u32) -> Image {
    let planes: Vec<Vec<u16>> = (0..3u32)
        .map(|c| {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let wave = ((x as f32 * 0.07 + c as f32).sin() * 40.0 + (y as f32 * 0.05).cos() * 30.0) as i32;
                    let noise = ((i.wrapping_mul(2_654_435_761) >> 24) % 9) as i32;
                    (128 + wave + noise + (x / 16 * 3) as i32).clamp(0, 255) as u16
                })
                .collect()
        })
        .collect();
    Image::from_planes(w, h, 8, ColorType::Rgb, &planes).unwrap()
}

fn psnr(a: &Image, b: &Image) -> f64 {
    let (x, y) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    let mse = x.iter().zip(y).map(|(&p, &q)| (f64::from(p) - f64::from(q)).powi(2)).sum::<f64>() / x.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn lossy_streams_decode_everywhere_with_the_same_picture() {
    for (w, h) in [(8, 8), (17, 9), (64, 64), (100, 75), (300, 270)] {
        let image = picture(w, h);
        let mut last = usize::MAX;
        for quality in [95u8, 80, 50] {
            let stream = image.encode(Encode::JxlLossy { quality }).unwrap();
            let own = decode(&stream).unwrap();
            let name = format!("{w}x{h} quality {quality}");
            assert_eq!((own.width(), own.height()), (w, h), "{name}");
            let p = psnr(&image, &own);
            eprintln!("{name}: {} bytes, PSNR {p:.1}", stream.len());
            assert!(p > 25.0, "{name}: PSNR {p}");
            if let Ok(reference) = jxl_reference::decode(&stream) {
                let q = psnr(&own, &reference);
                assert!(q > 45.0, "{name}: jxl-oxide differs from the own decoder, PSNR {q}");
            }
            assert!(stream.len() <= last, "{name}: size grows");
            last = stream.len();
        }
    }
}
