//! DWAA and DWAB encoding: lossy colour within a tolerance, alpha and FLOAT channels exact.
#![cfg(feature = "exr")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, EncodeFloat, ExrCompression, FloatImage, decode_float};

fn picture(w: usize, h: usize, color: ColorType) -> FloatImage {
    let channels = color.channels();
    let samples = (0..w * h * channels)
        .map(|i| {
            let (pixel, c) = (i / channels, i % channels);
            let (x, y) = ((pixel % w) as f32, (pixel / w) as f32);
            if color.has_alpha() && c == channels - 1 {
                ((x as usize + y as usize) % 5) as f32 / 4.0
            } else {
                0.1 + 0.8 * ((x * 0.07 + c as f32).sin() * (y * 0.05).cos()).abs()
            }
        })
        .collect();
    FloatImage::new(w as u32, h as u32, color, samples).unwrap()
}

fn encode(image: &FloatImage, half: bool, compression: ExrCompression) -> Vec<u8> {
    image.encode(EncodeFloat::ExrWith { half, compression }).unwrap()
}

#[test]
fn dwa_round_trips_within_tolerance_and_shrinks() {
    for (w, h) in [(1usize, 1usize), (5, 3), (64, 64), (203, 141), (37, 300)] {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            let image = picture(w, h, color);
            let reference = decode_float(&encode(&image, true, ExrCompression::None)).unwrap();
            for compression in [ExrCompression::Dwaa, ExrCompression::Dwab] {
                let packed = encode(&image, true, compression);
                let decoded = decode_float(&packed).unwrap();
                assert_eq!((decoded.width(), decoded.height()), (w as u32, h as u32));
                let channels = color.channels();
                for (i, (a, b)) in reference.data().iter().zip(decoded.data()).enumerate() {
                    let alpha = color.has_alpha() && i % channels == channels - 1;
                    let tolerance = if alpha { 0.0 } else { 0.08 };
                    assert!(
                        (a - b).abs() <= tolerance,
                        "{w}x{h} {color:?} {compression:?} sample {i}: {a} vs {b}"
                    );
                }
                if w * h >= 4096 {
                    assert!(packed.len() * 2 < encode(&image, true, ExrCompression::None).len());
                }
            }
        }
    }
}

#[test]
fn dwa_keeps_float_channels_exact() {
    let image = picture(70, 33, ColorType::Rgba);
    let plain = decode_float(&encode(&image, false, ExrCompression::None)).unwrap();
    for compression in [ExrCompression::Dwaa, ExrCompression::Dwab] {
        assert_eq!(
            decode_float(&encode(&image, false, compression)).unwrap().data(),
            plain.data()
        );
    }
}

#[test]
fn quality_level_trades_size_for_error() {
    let image = picture(256, 256, ColorType::Rgb);
    let reference = decode_float(&encode(&image, true, ExrCompression::None)).unwrap();
    let measure = |compression| {
        let packed = encode(&image, true, compression);
        let decoded = decode_float(&packed).unwrap();
        let error: f32 = reference
            .data()
            .iter()
            .zip(decoded.data())
            .map(|(a, b)| (a - b).abs())
            .sum();
        (packed.len(), error)
    };
    let (fine_size, fine_error) = measure(ExrCompression::DwaaWith { level: 5 });
    let (default_size, default_error) = measure(ExrCompression::Dwaa);
    let (coarse_size, coarse_error) = measure(ExrCompression::DwabWith { level: 400 });
    assert_eq!(default_size, measure(ExrCompression::DwaaWith { level: 45 }).0);
    assert!(fine_size > default_size && default_size > coarse_size);
    assert!(fine_error < default_error && default_error < coarse_error);
}
