//! JPEG XL files made with rarely used `cjxl` options against the decoding of `djxl` (`tests/data/jxl_libjxl`, written by `scripts/make_jxl_libjxl_fixtures.sh`; the reference of `lz77_across_channels` is from jxl-oxide).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imagia::{Decode, Frame, Image};

fn frames(name: &str) -> Vec<Frame> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jxl_libjxl");
    Decode::new(&std::fs::read(path.join(name)).unwrap()).frames().unwrap()
}

fn assert_same(name: &str, own: &Image, reference: &Image) {
    let reference = reference.to_color(own.color());
    assert_eq!(
        (own.width(), own.height()),
        (reference.width(), reference.height()),
        "{name}"
    );
    let worst = own
        .as_u8()
        .unwrap()
        .iter()
        .zip(reference.as_u8().unwrap())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(1), "{name}: worst difference {worst:?}");
}

fn check(name: &str, frame_count: usize) {
    let (own, reference) = (frames(&format!("{name}.jxl")), frames(&format!("{name}.png")));
    assert_eq!((own.len(), reference.len()), (frame_count, frame_count), "{name}");
    for (k, (own, reference)) in own.iter().zip(&reference).enumerate() {
        assert_same(&format!("{name} frame {k}"), &own.image, &reference.image);
    }
}

#[test]
fn an_lf_frame_of_an_rgb_encoded_image_is_used() {
    check("lf_frame_rgb", 1);
}

#[test]
fn an_lf_frame_of_a_cropped_frame_covers_the_image() {
    check("lf_frame_cropped", 2);
}

/// `djxl` 0.11.1 drops the rest of the copy where a channel has a single symbol, which changes colours by up to 34 (`docs/EXTERNAL_DEPS.md`).
#[test]
fn an_lz77_copy_goes_on_in_the_next_channel() {
    check("lz77_across_channels", 1);
}

#[test]
fn palettes_with_deltas_and_indices_past_the_end() {
    check("delta_palette", 1);
    check("palette_index_past_the_end", 1);
}

#[test]
fn noise_is_added_at_the_size_after_upsampling() {
    check("noise_resampled", 1);
    check("noise_lf_frame", 1);
}

#[test]
fn noise_of_rgb_encoded_images() {
    check("noise_gray_rgb", 1);
    check("noise_modular_rgb", 1);
}

#[test]
fn every_animation_frame_has_its_own_noise() {
    check("noise_animation", 3);
}

#[test]
fn alpha_coded_smaller_than_the_colour_is_upsampled_in_one_step() {
    check("alpha_resampled_more", 1);
}

#[test]
fn patches_of_a_gray_rgb_encoded_image() {
    check("patches_gray_rgb", 1);
}

#[test]
fn a_reference_frame_of_patches_may_be_larger_than_the_image() {
    check("patches_larger_than_the_image", 1);
}
