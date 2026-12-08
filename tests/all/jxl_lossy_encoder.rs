//! The own lossy JPEG XL encoder: decoded by the own decoder, jxl-oxide and libjxl (`djxl`) when installed.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imgalifier::{ColorType, Encode, Image, decode};

use crate::jxl_reference;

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
    let mse = x
        .iter()
        .zip(y)
        .map(|(&p, &q)| (f64::from(p) - f64::from(q)).powi(2))
        .sum::<f64>()
        / x.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn lossy_streams_decode_everywhere_with_the_same_picture() {
    for (w, h) in [(8, 8), (17, 9), (64, 64), (100, 75), (300, 270), (2100, 12)] {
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
            if let Some(reference) = djxl(&stream, &format!("{w}x{h}q{quality}")) {
                let q = psnr(&own, &reference);
                assert!(q > 45.0, "{name}: libjxl differs from the own decoder, PSNR {q}");
            }
            if let Ok(reference) = jxl_reference::decode(&stream) {
                let q = psnr(&own, &reference);
                assert!(q > 45.0, "{name}: jxl-oxide differs from the own decoder, PSNR {q}");
            }
            assert!(stream.len() <= last, "{name}: size grows");
            last = stream.len();
        }
    }
}

fn samples(image: &Image) -> Vec<f64> {
    match (image.as_u8(), image.as_u16()) {
        (Some(v), _) => v.iter().map(|&x| f64::from(x)).collect(),
        (_, Some(v)) => v.iter().map(|&x| f64::from(x)).collect(),
        _ => panic!("unexpected sample layout"),
    }
}

fn psnr_of(a: &Image, b: &Image) -> f64 {
    let (x, y) = (samples(a), samples(b));
    let peak = f64::from((1u32 << a.bits().max(8)) - 1);
    let mse = x.iter().zip(&y).map(|(p, q)| (p - q).powi(2)).sum::<f64>() / x.len() as f64;
    10.0 * (peak * peak / mse.max(1e-12)).log10()
}

fn djxl(stream: &[u8], name: &str) -> Option<Image> {
    let dir = std::path::Path::new("tmp/test_out/jxl_lossy");
    std::fs::create_dir_all(dir).ok()?;
    let (input, output) = (dir.join(format!("{name}.jxl")), dir.join(format!("{name}.png")));
    std::fs::write(&input, stream).ok()?;
    let ok = std::process::Command::new("djxl")
        .arg(&input)
        .arg(&output)
        .arg("--quiet")
        .status()
        .ok()?
        .success();
    let image = ok.then(|| decode(&std::fs::read(&output).ok()?).ok()).flatten();
    let _ = (std::fs::remove_file(&input), std::fs::remove_file(&output));
    image
}

#[test]
fn gray_and_deep_images_keep_their_type_and_look_alike() {
    for (color, bits) in [
        (ColorType::Gray, 8u8),
        (ColorType::Gray, 16),
        (ColorType::Rgb, 16),
        (ColorType::Rgb, 10),
    ] {
        let (w, h) = (90u32, 70u32);
        let max = (1u32 << bits) - 1;
        let planes: Vec<Vec<u16>> = (0..color.channels() as u32)
            .map(|c| {
                (0..w * h)
                    .map(|i| (((i % w) * 5 + (i / w) * 3 + c * 20) * max / 600).min(max) as u16)
                    .collect()
            })
            .collect();
        let image = Image::from_planes(w, h, bits, color, &planes).unwrap();
        let stream = image.encode(Encode::JxlLossy { quality: 90 }).unwrap();
        let own = decode(&stream).unwrap();
        let name = format!("{color:?} {bits} bits");
        assert_eq!((own.color(), own.bits()), (color, bits), "{name}");
        assert!(psnr_of(&image, &own) > 35.0, "{name}: {}", psnr_of(&image, &own));
        if let Some(reference) = djxl(&stream, &format!("{color:?}{bits}")).filter(|_| bits != 10) {
            assert_eq!(
                (reference.color(), reference.bits()),
                (color, bits),
                "libjxl type: {name}"
            );
            assert!(
                psnr_of(&image, &reference) > 35.0,
                "libjxl: {name}: {}",
                psnr_of(&image, &reference)
            );
        }
    }
}
