//! Lossy WebP encoder: the rate distortion mode choice and fitted probabilities must keep the error low for the size.
#![cfg(feature = "webp")]
#![allow(clippy::unwrap_used, reason = "test helpers on known-size buffers")]

use imagia::{ColorType, Decode, Encode, Image};

const SIZE: usize = 160;

fn picture() -> Image {
    let mut data = Vec::with_capacity(SIZE * SIZE * 3);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let edge = if x + y > SIZE { 70.0 } else { 0.0 };
            for c in 0..3 {
                let wave = (x as f32 * 0.07 + c as f32).sin() * (y as f32 * 0.05).cos();
                data.push((90.0 + 60.0 * wave + edge).clamp(0.0, 255.0) as u8);
            }
        }
    }
    Image::from_u8(SIZE as u32, SIZE as u32, ColorType::Rgb, data).unwrap()
}

fn shallow_waves() -> Image {
    const SIDE: usize = 640;
    let mut data = Vec::with_capacity(SIDE * SIDE * 3);
    for y in 0..SIDE {
        for x in 0..SIDE {
            for c in 0..3 {
                let wave = (x as f32 * 0.013 + c as f32).sin() * (y as f32 * 0.017).cos();
                data.push((120.0 + 40.0 * wave) as u8);
            }
        }
    }
    Image::from_u8(SIDE as u32, SIDE as u32, ColorType::Rgb, data).unwrap()
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn smooth_picture_is_small_and_close_to_the_source() {
    let source = picture();
    let file = source.encode(Encode::WebpLossy { quality: 75 }).unwrap();
    let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
    let db = psnr(source.as_u8().unwrap(), decoded.as_u8().unwrap());
    assert!(db > 36.0, "{db} dB");
    assert!(file.len() < SIZE * SIZE * 3 / 12, "{} bytes", file.len());
}

#[test]
fn higher_quality_lowers_the_error() {
    let source = picture();
    let error = |quality| {
        let file = source.encode(Encode::WebpLossy { quality }).unwrap();
        let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
        psnr(source.as_u8().unwrap(), decoded.as_u8().unwrap())
    };
    assert!(error(90) > error(50) + 2.0);
}

/// A macroblock marked as skipped has to be one that the encoder predicts from as empty, otherwise the error adds up
/// over the picture.
#[test]
fn low_quality_does_not_drift_away_from_the_source() {
    for (quality, least) in [(0, 30.0), (10, 31.0), (25, 34.0), (40, 36.0), (55, 39.0)] {
        let source = shallow_waves();
        let file = source.encode(Encode::WebpLossy { quality }).unwrap();
        let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
        let db = psnr(source.as_u8().unwrap(), decoded.as_u8().unwrap());
        assert!(db > least, "quality {quality}: {db} dB");
    }
}

#[test]
fn odd_sizes_and_alpha_round_trip() {
    for (w, h) in [(1usize, 1usize), (3, 17), (16, 16), (17, 5), (33, 31), (64, 1)] {
        for channels in [3usize, 4] {
            let data: Vec<u8> = (0..w * h * channels)
                .map(|i| ((i * 37 + (i / w.max(1)) * 11) % 251) as u8)
                .collect();
            let color = if channels == 3 { ColorType::Rgb } else { ColorType::Rgba };
            let source = Image::from_u8(w as u32, h as u32, color, data).unwrap();
            let file = source.encode(Encode::WebpLossy { quality: 80 }).unwrap();
            let decoded = Decode::new(&file).run().unwrap();
            assert_eq!((decoded.width(), decoded.height()), (w as u32, h as u32), "{w}x{h}");
        }
    }
}

#[test]
fn the_last_macroblock_keeps_its_brightness() {
    const TOLERANCE: u8 = 6;
    for (w, h) in [(1, 1), (7, 5), (16, 16), (65, 33)] {
        for level in [0, 40, 200, 255] {
            for quality in [5, 50, 100] {
                let source = Image::filled(w, h, 8, ColorType::Rgb, &[u16::from(level); 3]).unwrap();
                let file = source.encode(Encode::WebpLossy { quality }).unwrap();
                let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
                let worst = decoded.as_u8().unwrap().iter().map(|v| v.abs_diff(level)).max();
                assert!(
                    worst <= Some(TOLERANCE),
                    "{w}x{h}, level {level}, quality {quality}: {worst:?}"
                );
            }
        }
    }
}
