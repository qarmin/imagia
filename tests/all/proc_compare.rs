#![cfg(feature = "proc")]
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Image,
    proc::{Rect, compare, compare_u8, diff_image, write_diff_u8},
};

const RED: [u8; 4] = [255, 0, 0, 255];

fn rgba(width: u32, height: u32, pixel: [u8; 4]) -> Image {
    Image::from_u8(width, height, ColorType::Rgba, pixel.repeat((width * height) as usize)).unwrap()
}

fn poke(image: &mut Image, x: u32, y: u32, pixel: [u8; 4]) {
    let index = ((y * image.width() + x) * 4) as usize;
    image.as_u8_mut().unwrap()[index..index + 4].copy_from_slice(&pixel);
}

#[test]
fn identical_images_have_no_differences() {
    let comparison = compare(&rgba(4, 3, [9, 9, 9, 255]), &rgba(4, 3, [9, 9, 9, 255]), 0).unwrap();
    assert!(comparison.is_identical() && comparison.bounds.is_none());
    assert_eq!(
        (comparison.total, comparison.max_delta, comparison.percent()),
        (12, 0, 0.0)
    );
}

#[test]
fn changed_pixels_are_counted_boxed_and_respect_the_tolerance() {
    let base = rgba(10, 10, [100, 100, 100, 255]);
    let mut changed = base.clone();
    poke(&mut changed, 2, 3, [110, 100, 100, 255]);
    poke(&mut changed, 6, 5, [100, 100, 130, 255]);
    let strict = compare(&base, &changed, 0).unwrap();
    assert_eq!(
        (strict.differing, strict.max_delta, strict.bounds),
        (2, 30, Some(Rect::new(2, 3, 5, 3)))
    );
    assert_eq!(compare(&base, &changed, 10).unwrap().differing, 1);
    assert_eq!(compare(&base, &changed, 30).unwrap().differing, 0);
    assert!((strict.percent() - 2.0).abs() < 1e-9);
}

#[test]
fn borrowed_buffers_compare_like_images() {
    let base = rgba(5, 2, [0, 50, 100, 255]);
    let mut changed = base.clone();
    poke(&mut changed, 4, 1, [0, 50, 100, 200]);
    let of_images = compare(&base, &changed, 3).unwrap();
    let of_buffers = compare_u8(5, 4, base.as_u8().unwrap(), changed.as_u8().unwrap(), 3).unwrap();
    assert_eq!(of_images, of_buffers);
    assert_eq!(of_images.bounds, Some(Rect::new(4, 1, 1, 1)));
}

#[test]
fn sixteen_bit_samples_are_compared_in_their_own_units() {
    let base = Image::from_u16(2, 1, 16, ColorType::Gray, vec![1000, 60000]).unwrap();
    let changed = Image::from_u16(2, 1, 16, ColorType::Gray, vec![1000, 59000]).unwrap();
    let comparison = compare(&base, &changed, 999).unwrap();
    assert_eq!((comparison.differing, comparison.max_delta), (1, 1000));
    assert_eq!(compare(&base, &changed, 1000).unwrap().differing, 0);
}

#[test]
fn different_shapes_or_buffers_cannot_be_compared() {
    compare(&rgba(2, 2, [0; 4]), &rgba(3, 2, [0; 4]), 0).unwrap_err();
    let gray = Image::from_u8(2, 2, ColorType::Gray, vec![0; 4]).unwrap();
    compare(&gray, &rgba(2, 2, [0; 4]), 0).unwrap_err();
    compare_u8(2, 4, &[0; 16], &[0; 12], 0).unwrap_err();
    compare_u8(3, 4, &[0; 16], &[0; 16], 0).unwrap_err();
    compare_u8(2, 0, &[], &[], 0).unwrap_err();
    assert_eq!(compare_u8(0, 4, &[], &[], 0).unwrap().total, 0);
}

#[test]
fn the_diff_image_marks_only_differences_in_red() {
    let base = rgba(3, 1, [0, 0, 0, 255]);
    let mut changed = base.clone();
    poke(&mut changed, 1, 0, [255, 255, 255, 255]);
    let diff = diff_image(&base, &changed, 0).unwrap();
    assert_eq!(diff.color(), ColorType::Rgba);
    assert_eq!(
        diff.as_u8().unwrap(),
        [[191, 191, 191, 255], RED, [191, 191, 191, 255]].concat()
    );
}

#[test]
fn the_diff_image_washes_the_first_image_out_and_drops_its_alpha() {
    let base = rgba(1, 1, [255, 100, 8, 40]);
    let diff = diff_image(&base, &base, 0).unwrap();
    assert_eq!(diff.as_u8().unwrap(), [254, 216, 193, 255]);
}

#[test]
fn borrowed_buffers_write_the_same_diff_as_images() {
    let base = rgba(4, 2, [10, 120, 250, 255]);
    let mut changed = base.clone();
    poke(&mut changed, 3, 0, [10, 121, 250, 255]);
    let mut out = vec![0; 4 * 2 * 4];
    write_diff_u8(4, 4, base.as_u8().unwrap(), changed.as_u8().unwrap(), 0, &mut out).unwrap();
    assert_eq!(out, diff_image(&base, &changed, 0).unwrap().as_u8().unwrap());
    assert_eq!(out[12..16], RED);
}

#[test]
fn gray_buffers_are_washed_as_gray_and_wrong_outputs_are_refused() {
    let mut out = vec![0; 8];
    write_diff_u8(2, 1, &[0, 200], &[0, 0], 0, &mut out).unwrap();
    assert_eq!(out, [[191, 191, 191, 255], RED].concat());
    write_diff_u8(2, 1, &[0, 200], &[0, 0], 0, &mut [0; 4]).unwrap_err();
    write_diff_u8(1, 5, &[0; 5], &[0; 5], 0, &mut [0; 4]).unwrap_err();
}

#[test]
fn a_sixteen_bit_diff_is_drawn_from_the_eight_bit_colours() {
    let base = Image::from_u16(2, 1, 16, ColorType::Gray, vec![0, 65535]).unwrap();
    let changed = Image::from_u16(2, 1, 16, ColorType::Gray, vec![500, 65535]).unwrap();
    let diff = diff_image(&base, &changed, 499).unwrap();
    assert_eq!(diff.as_u8().unwrap(), [RED, [254, 254, 254, 255]].concat());
}
