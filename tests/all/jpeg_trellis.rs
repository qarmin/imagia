//! `Encode::JpegTrellis`: smaller than `JpegOptimized` at the same quality, close in error, valid for every layout.
#![allow(clippy::unwrap_used, reason = "test helpers on known-size buffers")]

use imagia::{ColorType, Decode, Encode, Image, Subsampling};

fn picture(w: usize, h: usize, color: ColorType) -> Image {
    let channels = color.channels();
    let mut seed = 7u32;
    let data = (0..w * h * channels)
        .map(|i| {
            let (pixel, c) = (i / channels, i % channels);
            let (x, y) = ((pixel % w) as f32, (pixel / w) as f32);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 24) as f32 - 128.0) * 0.08;
            (110.0 + 70.0 * ((x * 0.06 + c as f32).sin() * (y * 0.045).cos()) + noise).clamp(0.0, 255.0) as u8
        })
        .collect();
    Image::from_u8(w as u32, h as u32, color, data).unwrap()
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
fn trellis_is_smaller_and_close_in_error() {
    let source = picture(192, 160, ColorType::Rgb);
    for subsampling in [Subsampling::S420, Subsampling::S444] {
        let plain = source
            .encode(Encode::JpegOptimized {
                quality: 80,
                subsampling,
            })
            .unwrap();
        let trellis = source
            .encode(Encode::JpegTrellis {
                quality: 80,
                subsampling,
            })
            .unwrap();
        assert!(
            trellis.len() * 100 < plain.len() * 96,
            "{} against {}",
            trellis.len(),
            plain.len()
        );
        let from_plain = Decode::new(&plain).run().unwrap();
        let from_trellis = Decode::new(&trellis).run().unwrap();
        let loss = psnr(&source, &from_plain) - psnr(&source, &from_trellis);
        assert!((-0.5..2.0).contains(&loss), "{loss} dB lost");
    }
}

#[test]
fn trellis_handles_gray_and_odd_sizes() {
    for (w, h, color) in [
        (1, 1, ColorType::Gray),
        (17, 9, ColorType::Rgb),
        (64, 3, ColorType::Gray),
        (33, 40, ColorType::Rgba),
    ] {
        let source = picture(w, h, color);
        let file = source
            .encode(Encode::JpegTrellis {
                quality: 75,
                subsampling: Subsampling::S420,
            })
            .unwrap();
        let decoded = Decode::new(&file).run().unwrap();
        assert_eq!((decoded.width(), decoded.height()), (w as u32, h as u32));
    }
}

#[test]
fn progressive_trellis_is_smaller_than_progressive() {
    let source = picture(192, 160, ColorType::Rgb);
    let subsampling = Subsampling::S420;
    let plain = source
        .encode(Encode::JpegProgressive {
            quality: 80,
            subsampling,
        })
        .unwrap();
    let trellis = source
        .encode(Encode::JpegProgressiveTrellis {
            quality: 80,
            subsampling,
        })
        .unwrap();
    assert!(
        trellis.len() * 100 < plain.len() * 96,
        "{} against {}",
        trellis.len(),
        plain.len()
    );
    let decoded = Decode::new(&trellis).run().unwrap();
    assert!(psnr(&source, &decoded) > 30.0);
}
