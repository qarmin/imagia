//! Premultiplying, checking the alpha of and halving borrowed 8-bit RGBA buffers.
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Image,
    ops::{is_opaque_rgba8, premultiply_rgba8, unpremultiply_rgba8},
};

fn every_colour_and_alpha() -> Vec<u8> {
    (0..=u8::MAX)
        .flat_map(|alpha| (0..=u8::MAX).flat_map(move |colour| [colour, colour, colour, alpha]))
        .collect()
}

#[test]
fn premultiply_matches_the_image_method_for_every_pair() {
    let straight = every_colour_and_alpha();
    let mut slice = straight.clone();
    premultiply_rgba8(&mut slice);
    let image = Image::from_u8(256, 256, ColorType::Rgba, straight).unwrap();
    assert_eq!(image.premultiply_alpha().into_rgba8(), slice);
}

#[test]
fn unpremultiply_matches_the_image_method_for_every_pair() {
    let premultiplied = every_colour_and_alpha();
    let mut slice = premultiplied.clone();
    unpremultiply_rgba8(&mut slice);
    let image = Image::from_u8(256, 256, ColorType::Rgba, premultiplied).unwrap();
    assert_eq!(image.unpremultiply_alpha().into_rgba8(), slice);
}

#[test]
fn round_trip_and_trailing_bytes() {
    let mut pixels = vec![255, 100, 0, 128, 9, 9, 9, 255, 200, 200, 200, 0, 7, 7];
    premultiply_rgba8(&mut pixels);
    assert_eq!(pixels, [128, 50, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0, 7, 7]);
    unpremultiply_rgba8(&mut pixels);
    assert_eq!(pixels, [255, 100, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0, 7, 7]);
}

#[test]
fn opaque_looks_only_at_alpha() {
    assert!(is_opaque_rgba8(&[]));
    assert!(is_opaque_rgba8(&[10, 20, 30, 255, 1, 2, 3, 255, 0]));
    let mut long = vec![255; 64 * 3 + 8];
    long[64] = 0;
    assert!(is_opaque_rgba8(&long), "a colour byte is no alpha");
    for at in [3, 64 + 27, 64 * 3 + 7] {
        long[at] = 254;
        assert!(!is_opaque_rgba8(&long), "alpha at {at}");
        long[at] = 255;
    }
}

#[test]
fn halving_weights_colour_by_alpha_and_repeats_an_odd_edge() {
    use imagia::ops::halve_rgba8;
    let pixels = [255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 255];
    assert_eq!(
        halve_rgba8(3, 1, &pixels).unwrap(),
        (2, 1, vec![255, 0, 0, 128, 0, 0, 255, 255])
    );
    let grey: Vec<u8> = [100, 100, 100, 200].repeat(4 * 3);
    assert_eq!(
        halve_rgba8(4, 3, &grey).unwrap(),
        (2, 2, [100, 100, 100, 200].repeat(4))
    );
    assert_eq!(halve_rgba8(1, 1, &[1, 2, 3, 4]).unwrap(), (1, 1, vec![1, 2, 3, 4]));
    halve_rgba8(2, 2, &pixels).unwrap_err();
    halve_rgba8(0, 3, &[]).unwrap_err();
}
