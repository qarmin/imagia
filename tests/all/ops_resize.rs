//! Premultiplied alpha, fractional source boxes and the extra resampling filters of `Image::resize`.
#![cfg(feature = "resize")]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Image, ops::Filter};

#[test]
fn transparent_pixels_do_not_bleed_their_colour() {
    let mut data = Vec::new();
    for x in 0..8u8 {
        data.extend_from_slice(if x < 4 { &[200, 100, 50, 255] } else { &[0, 255, 0, 0] });
    }
    let image = Image::from_u8(8, 1, ColorType::Rgba, data).unwrap();
    let small = image.resize(3, 1, Filter::Bilinear).unwrap();
    for px in small.as_u8().unwrap().chunks(4).filter(|p| p[3] > 0) {
        assert!(
            px[..3].iter().zip([200u8, 100, 50]).all(|(a, b)| a.abs_diff(b) <= 1),
            "{px:?}"
        );
    }
}

#[test]
fn shallow_pictures_with_alpha_keep_their_values() {
    let samples = [1000u16, 500, 20, 1023, 1000, 500, 20, 300].repeat(32);
    let image = Image::from_u16(8, 8, 10, ColorType::Rgba, samples).unwrap();
    let small = image.resize(2, 2, Filter::Box).unwrap();
    for px in small.samples_u16().chunks(4) {
        assert!(
            px[0].abs_diff(1000) <= 2 && px[1].abs_diff(500) <= 2 && px[2].abs_diff(20) <= 2,
            "{px:?}"
        );
        assert!(px[3] <= 1023);
    }
}

#[test]
fn fractional_box_resizes_in_one_pass() {
    let image = Image::from_u8(16, 4, ColorType::Gray, (0..64u8).map(|i| (i % 16) * 10).collect()).unwrap();
    let part = image.resize_crop((4.5, 0.0, 8.0, 4.0), 4, 2, Filter::Bilinear).unwrap();
    assert_eq!((part.width(), part.height()), (4, 2));
    let row = part.as_u8().unwrap();
    assert!(row[0] > 40 && row[3] < 120 && row[0] < row[3], "{row:?}");
    image
        .resize_crop((10.0, 0.0, 8.0, 4.0), 4, 2, Filter::Bilinear)
        .unwrap_err();
    image
        .resize_crop((0.0, 0.0, 0.0, 4.0), 4, 2, Filter::Bilinear)
        .unwrap_err();
}

#[test]
fn imagemagick_filters_keep_a_ramp_monotonic_enough() {
    let image = Image::from_u8(32, 4, ColorType::Gray, (0..128).map(|i| ((i % 32) * 8) as u8).collect()).unwrap();
    for filter in [
        Filter::Hamming,
        Filter::Mitchell,
        Filter::Lanczos2,
        Filter::Hermite,
        Filter::Robidoux,
        Filter::Hann,
        Filter::Bohman,
    ] {
        let out = image.resize(16, 2, filter).unwrap();
        let row = &out.as_u8().unwrap()[..16];
        assert!(row[2] < row[8] && row[8] < row[13], "{filter:?} {row:?}");
    }
}

#[test]
fn cmyk_resizes_without_treating_black_as_alpha() {
    let image = Image::from_u8(8, 1, ColorType::Cmyk, [200u8, 100, 50, 10].repeat(8)).unwrap();
    let small = image.resize(3, 1, Filter::Bilinear).unwrap();
    for px in small.as_u8().unwrap().chunks(4) {
        assert!(
            px.iter().zip([200u8, 100, 50, 10]).all(|(a, b)| a.abs_diff(b) <= 1),
            "{px:?}"
        );
    }
}

#[test]
fn premultiplied_pixels_resize_as_they_are() {
    let mut data = Vec::new();
    for x in 0..8u8 {
        data.extend_from_slice(if x < 4 { &[100, 50, 25, 128] } else { &[0, 0, 0, 0] });
    }
    let image = Image::from_u8(8, 1, ColorType::Rgba, data).unwrap();
    let half = image.resize_premultiplied(2, 1, Filter::Box).unwrap();
    let px = half.as_u8().unwrap();
    assert!(
        px[..4]
            .iter()
            .zip([100u8, 50, 25, 128])
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "{px:?}"
    );
    assert!(px[4..].iter().all(|&s| s <= 1), "{px:?}");
}

#[test]
fn float_cmyk_and_alpha_edges_resize_once_premultiplied() {
    let cmyk = imagia::FloatImage::new(8, 1, ColorType::Cmyk, [0.8f32, 0.4, 0.2, 0.1].repeat(8)).unwrap();
    let small = cmyk.resize(3, 1, Filter::Bilinear).unwrap();
    for px in small.data().chunks(4) {
        assert!(
            px.iter()
                .zip([0.8f32, 0.4, 0.2, 0.1])
                .all(|(a, b)| (a - b).abs() < 1e-4),
            "{px:?}"
        );
    }
    let mut data = Vec::new();
    for x in 0..8 {
        data.extend_from_slice(if x < 4 {
            &[1.0f32, 0.0, 0.0, 1.0]
        } else {
            &[0.0, 0.0, 1.0, 0.25]
        });
    }
    let edge = imagia::FloatImage::new(8, 1, ColorType::Rgba, data).unwrap();
    let half = edge.resize(1, 1, Filter::Box).unwrap();
    let px = half.data();
    // premultiplied box average: red 1.0 / (1.0 + 0.25), blue 0.25 / 1.25, alpha (1.0 + 0.25) / 2
    assert!(
        (px[0] - 0.8).abs() < 1e-3 && (px[2] - 0.2).abs() < 1e-3 && (px[3] - 0.625).abs() < 1e-3,
        "{px:?}"
    );
}
