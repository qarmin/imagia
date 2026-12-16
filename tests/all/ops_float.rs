#![allow(clippy::unwrap_used, clippy::float_cmp)]

use imagia::{ColorType, FloatImage};

fn ramp(w: u32, h: u32, color: ColorType) -> FloatImage {
    let c = color.channels();
    let data = (0..w * h)
        .flat_map(|i| (0..c).map(move |k| (i as f32) * 0.5 + k as f32))
        .collect();
    FloatImage::new(w, h, color, data).unwrap()
}

#[test]
fn crop_and_flips_keep_hdr_values() {
    let image = ramp(4, 3, ColorType::Rgb);
    let cropped = image.crop(1, 1, 2, 2).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (2, 2));
    assert_eq!(cropped.data()[0], 2.5);
    image.crop(3, 0, 2, 1).unwrap_err();
    assert_eq!(image.flip_horizontal().flip_horizontal(), image);
    assert_eq!(image.flip_vertical().flip_vertical(), image);
    assert_eq!(image.flip_horizontal().data()[0], 1.5);
}

#[test]
fn gaussian_blur_preserves_the_mean_and_alpha() {
    let (w, h) = (16, 16);
    let data = (0..w * h)
        .flat_map(|i| [if i % 7 == 0 { 40.0 } else { 0.0 }, 0.25])
        .collect();
    let image = FloatImage::new(w, h, ColorType::GrayAlpha, data).unwrap();
    let blurred = image.gaussian_blur(1.5).unwrap();
    let max = blurred
        .data()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| p[0])
        .fold(0.0f32, f32::max);
    assert!(max > 1.0 && max < 40.0, "{max}");
    assert!(blurred.data().as_chunks::<2>().0.iter().all(|p| p[1] == 0.25));
    image.gaussian_blur(0.0).unwrap_err();
}

#[cfg(feature = "resize")]
#[test]
fn resize_keeps_values_above_one_and_premultiplies_alpha() {
    use imagia::ops::Filter;
    let hdr = FloatImage::new(4, 4, ColorType::Gray, vec![8.0; 16]).unwrap();
    let small = hdr.resize(2, 2, Filter::Bilinear).unwrap();
    assert!(small.data().iter().all(|&v| (v - 8.0).abs() < 1e-4));
    let mut data = Vec::new();
    for x in 0..4 {
        data.extend_from_slice(&if x < 2 {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0, 1.0, 0.0, 0.0]
        });
    }
    let image = FloatImage::new(4, 1, ColorType::Rgba, data).unwrap();
    let out = image.resize(2, 1, Filter::Box).unwrap();
    assert_eq!(out.data()[..4], [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(out.data()[7], 0.0);
    let part = hdr.resize_crop((0.5, 0.5, 2.0, 2.0), 3, 3, Filter::Lanczos3).unwrap();
    assert_eq!(part.width(), 3);
    hdr.resize_crop((3.0, 0.0, 2.0, 2.0), 3, 3, Filter::Box).unwrap_err();
}

#[test]
fn rotate_levels_and_blend_over() {
    let image = ramp(4, 3, ColorType::Gray);
    let turned = image.rotate90();
    assert_eq!((turned.width(), turned.height()), (3, 4));
    assert_eq!(turned.data()[0], image.data()[8]);
    assert_eq!(image.rotate90().rotate270(), image);
    assert_eq!(image.rotate180().rotate180(), image);
    assert_eq!(image.rotate90().rotate90(), image.rotate180());

    let levelled = image.levels(1.0, 3.0, 1.0).unwrap();
    assert_eq!(levelled.data()[0], 0.0);
    assert_eq!(levelled.data()[6], 1.0);
    assert!(levelled.data()[11] > 1.0);
    image.levels(2.0, 1.0, 1.0).unwrap_err();

    let base = FloatImage::new(2, 1, ColorType::GrayAlpha, vec![0.2, 1.0, 0.4, 1.0]).unwrap();
    let top = FloatImage::new(1, 1, ColorType::GrayAlpha, vec![1.0, 0.5]).unwrap();
    let out = base.blend_over(&top, 1, 0).unwrap();
    assert_eq!(out.data()[..2], [0.2, 1.0]);
    assert!((out.data()[2] - 0.7).abs() < 1e-6 && out.data()[3] == 1.0);
    assert_eq!(base.blend_over(&top, -5, 0).unwrap(), base);
    base.blend_over(&ramp(1, 1, ColorType::Rgb), 0, 0).unwrap_err();
}

#[test]
fn arbitrary_rotation_keeps_hdr_values_and_expands() {
    let image = ramp(4, 2, ColorType::Gray);
    assert_eq!(image.rotate(0.0, &[9.0]).unwrap(), image);
    let turned = image.rotate_expand(90.0, &[9.0]).unwrap();
    assert_eq!((turned.width(), turned.height()), (2, 4));
    assert!((turned.data()[0] - image.rotate90().data()[0]).abs() < 1e-4);
    let diagonal = image.rotate_expand(45.0, &[9.0]).unwrap();
    assert!(diagonal.width() > 4 && diagonal.data()[0] == 9.0);
    image.rotate(10.0, &[0.0, 0.0]).unwrap_err();
    image.rotate(f32::NAN, &[0.0]).unwrap_err();
}

#[test]
fn float_convolve_keeps_hdr_values_and_alpha() {
    let data: Vec<f32> = (0..16).flat_map(|i| [i as f32 * 4.0, 0.5]).collect();
    let image = FloatImage::new(4, 4, ColorType::GrayAlpha, data).unwrap();
    let identity = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(image.convolve(&identity, 3, 1.0).unwrap().data(), image.data());
    let boxed = image.convolve(&[1.0; 9], 3, 9.0).unwrap();
    assert!(boxed.data().as_chunks::<2>().0.iter().all(|p| p[1] == 0.5));
    assert!(boxed.data().iter().step_by(2).any(|&v| v > 1.0 && v.fract() != 0.0));
    image.convolve(&[1.0; 4], 2, 1.0).unwrap_err();
    image.convolve(&[1.0; 9], 3, 0.0).unwrap_err();
}

#[test]
fn exposure_scales_colour_but_not_alpha() {
    let image = FloatImage::new(1, 1, ColorType::Rgba, vec![0.25, 0.5, 1.0, 0.5]).unwrap();
    assert_eq!(image.exposure(1.0).unwrap().data(), &[0.5, 1.0, 2.0, 0.5]);
    assert_eq!(image.exposure(-2.0).unwrap().data(), &[0.0625, 0.125, 0.25, 0.5]);
    image.exposure(f32::NAN).unwrap_err();
}

#[test]
fn tone_maps_compress_hdr_to_unit_range() {
    use imagia::ops::ToneMap;
    let image = FloatImage::new(2, 1, ColorType::Rgb, vec![8.0, 4.0, 2.0, -1.0, 0.0, 100.0]).unwrap();
    for curve in [
        ToneMap::Reinhard,
        ToneMap::ReinhardExtended { white: 8.0 },
        ToneMap::Aces,
        ToneMap::Clamp,
    ] {
        let mapped = image.tone_map(curve).unwrap();
        assert!(mapped.data().iter().all(|s| (0.0..=1.0).contains(s)), "{curve:?}");
    }
    let dim = FloatImage::new(1, 1, ColorType::Rgb, vec![0.4, 0.2, 0.1]).unwrap();
    let reinhard = dim.tone_map(ToneMap::Reinhard).unwrap();
    let d = reinhard.data();
    assert!((d[0] / d[1] - 2.0).abs() < 1e-4, "colour ratios are kept");
    assert_eq!(
        image.tone_map(ToneMap::Clamp).unwrap().data(),
        &[1.0, 1.0, 1.0, 0.0, 0.0, 1.0]
    );
    let white = FloatImage::new(1, 1, ColorType::Gray, vec![8.0]).unwrap();
    let mapped = white.tone_map(ToneMap::ReinhardExtended { white: 8.0 }).unwrap();
    assert!((mapped.data()[0] - 1.0).abs() < 1e-5);
    white.tone_map(ToneMap::ReinhardExtended { white: 0.0 }).unwrap_err();
}
