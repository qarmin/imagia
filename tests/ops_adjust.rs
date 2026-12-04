//! Pixel adjustments and canvas changes.
#![allow(clippy::unwrap_used)]
use imgalifier::{ColorType, Image};

#[test]
fn invert_keeps_alpha_and_is_an_involution() {
    let image = Image::from_u8(2, 1, ColorType::Rgba, vec![10, 20, 30, 40, 250, 0, 7, 255]).unwrap();
    let inverted = image.invert();
    assert_eq!(inverted.as_u8().unwrap(), &[245, 235, 225, 40, 5, 255, 248, 255]);
    assert_eq!(inverted.invert(), image);
    let deep = Image::from_u16(1, 1, 12, ColorType::Gray, vec![1000]).unwrap();
    assert_eq!(deep.invert().samples_u16(), [3095]);
}

#[test]
fn gamma_and_contrast_have_fixed_points() {
    let image = Image::from_u8(3, 1, ColorType::Gray, vec![0, 128, 255]).unwrap();
    assert_eq!(image.gamma(1.0), image);
    let bright = image.gamma(2.0);
    assert_eq!(bright.as_u8().unwrap()[0], 0);
    assert_eq!(bright.as_u8().unwrap()[2], 255);
    assert!(bright.as_u8().unwrap()[1] > 128);
    assert_eq!(image.brightness_contrast(0.0, 1.0), image);
    let flat = image.brightness_contrast(0.0, 0.0);
    assert!(flat.as_u8().unwrap().iter().all(|&v| v == 128));
}

#[test]
fn flatten_composites_over_the_background() {
    let image = Image::from_u8(
        3,
        1,
        ColorType::Rgba,
        vec![255, 0, 0, 255, 255, 0, 0, 0, 255, 0, 0, 128],
    )
    .unwrap();
    let flat = image.flatten(&[0, 0, 255]).unwrap();
    assert_eq!(flat.color(), ColorType::Rgb);
    assert_eq!(&flat.as_u8().unwrap()[..6], &[255, 0, 0, 0, 0, 255]);
    let half = &flat.as_u8().unwrap()[6..];
    assert!((i32::from(half[0]) - 128).abs() <= 1 && (i32::from(half[2]) - 127).abs() <= 1);
    image.flatten(&[0, 0]).unwrap_err();
}

#[test]
fn premultiplying_round_trips_for_opaque_pixels() {
    let image = Image::from_u8(2, 1, ColorType::Rgba, vec![100, 150, 200, 255, 100, 150, 200, 0]).unwrap();
    let premultiplied = image.premultiply_alpha();
    assert_eq!(premultiplied.as_u8().unwrap(), &[100, 150, 200, 255, 0, 0, 0, 0]);
    assert_eq!(
        &premultiplied.unpremultiply_alpha().as_u8().unwrap()[..4],
        &[100, 150, 200, 255]
    );
}

#[test]
fn pad_places_the_image_inside_the_fill() {
    let image = Image::from_u8(2, 1, ColorType::Gray, vec![1, 2]).unwrap();
    let padded = image.pad(1, 2, 0, 1, &[9]).unwrap();
    assert_eq!((padded.width(), padded.height()), (3, 4));
    assert_eq!(padded.as_u8().unwrap(), &[9, 9, 9, 9, 9, 9, 9, 1, 2, 9, 9, 9]);
    image.pad(1, 1, 1, 1, &[0, 0]).unwrap_err();
    image.pad(u32::MAX, 0, 1, 0, &[0]).unwrap_err();
}

#[test]
fn histogram_counts_every_sample() {
    let image = Image::from_u8(2, 2, ColorType::Gray, vec![0, 0, 255, 7]).unwrap();
    let h = image.histogram();
    assert_eq!((h[0][0], h[0][7], h[0][255]), (2, 1, 1));
    assert_eq!(h[0].iter().sum::<u64>(), 4);
}

#[test]
fn bilinear_resize_keeps_flat_images_and_interpolates() {
    let flat = Image::from_u8(3, 2, ColorType::Rgb, vec![40; 18]).unwrap();
    let big = flat.resize_bilinear(7, 5).unwrap();
    assert_eq!((big.width(), big.height()), (7, 5));
    assert!(big.as_u8().unwrap().iter().all(|&v| v == 40));
    let ramp = Image::from_u8(2, 1, ColorType::Gray, vec![0, 200]).unwrap();
    let wide = ramp.resize_bilinear(4, 1).unwrap();
    assert_eq!(wide.as_u8().unwrap(), &[0, 50, 150, 200]);
    assert_eq!(ramp.resize_bilinear(2, 1).unwrap(), ramp);
    ramp.resize_bilinear(0, 1).unwrap_err();
}

#[test]
fn bit_depth_conversion_scales_and_round_trips() {
    let image = Image::from_u8(3, 1, ColorType::Gray, vec![0, 128, 255]).unwrap();
    let deep = image.convert_bits(16).unwrap();
    assert_eq!((deep.bits(), deep.samples_u16()), (16, vec![0, 32896, 65535]));
    assert_eq!(deep.convert_bits(8).unwrap(), image);
    let one = image.convert_bits(1).unwrap();
    assert_eq!((one.bits(), one.samples_u16()), (1, vec![0, 1, 1]));
    assert_eq!(image.convert_bits(8).unwrap(), image);
    image.convert_bits(0).unwrap_err();
    image.convert_bits(17).unwrap_err();
}
