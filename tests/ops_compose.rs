//! Nearest neighbour resizing, free rotation, compositing, levels and saturation.
#![allow(clippy::unwrap_used)]
use imgalifier::{ColorType, Image};

fn gray(w: u32, h: u32, v: Vec<u8>) -> Image {
    Image::from_u8(w, h, ColorType::Gray, v).unwrap()
}

#[test]
fn nearest_resizing_repeats_and_drops_pixels() {
    let image = gray(2, 2, vec![1, 2, 3, 4]);
    assert_eq!(
        image.resize_nearest(4, 4).unwrap().as_u8().unwrap(),
        &[1, 1, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4]
    );
    let wide = gray(4, 1, vec![10, 20, 30, 40]);
    assert_eq!(wide.resize_nearest(2, 1).unwrap().as_u8().unwrap(), &[20, 40]);
    assert_eq!(image.resize_nearest(2, 2).unwrap(), image);
    image.resize_nearest(0, 2).unwrap_err();
}

#[test]
fn right_angles_match_the_exact_rotations() {
    let image = gray(3, 3, (1..=9).collect());
    assert_eq!(image.rotate(0.0, &[0]).unwrap(), image);
    assert_eq!(image.rotate(90.0, &[0]).unwrap(), image.rotate90());
    assert_eq!(image.rotate(180.0, &[0]).unwrap(), image.rotate180());
    assert_eq!(image.rotate(-90.0, &[0]).unwrap(), image.rotate270());
    let flat = gray(5, 5, vec![200; 25]);
    let turned = flat.rotate(45.0, &[7]).unwrap();
    let s = turned.as_u8().unwrap();
    assert_eq!((s[0], s[12], s[24]), (7, 200, 7));
    flat.rotate(10.0, &[0, 0]).unwrap_err();
    flat.rotate(f32::NAN, &[0]).unwrap_err();
}

#[test]
fn compositing_blends_by_alpha_and_clips_to_the_canvas() {
    let base = Image::from_u8(2, 1, ColorType::Rgb, vec![0, 0, 0, 100, 100, 100]).unwrap();
    let top = Image::from_u8(1, 1, ColorType::Rgba, vec![200, 0, 0, 255]).unwrap();
    let result = base.composite_over(&top, 1, 0).unwrap();
    assert_eq!(result.as_u8().unwrap(), &[0, 0, 0, 200, 0, 0]);
    let half = Image::from_u8(1, 1, ColorType::Rgba, vec![200, 100, 0, 128]).unwrap();
    let mixed = base.composite_over(&half, 0, 0).unwrap();
    assert_eq!(&mixed.as_u8().unwrap()[..3], &[100, 50, 0]);
    assert_eq!(base.composite_over(&top, 5, 5).unwrap(), base);
    assert_eq!(base.composite_over(&top, -1, 0).unwrap(), base);
    let deep = Image::from_u16(1, 1, 12, ColorType::Gray, vec![5]).unwrap();
    base.composite_over(&deep, 0, 0).unwrap_err();
}

#[test]
fn levels_and_saturation() {
    let image = gray(3, 1, vec![0, 128, 255]);
    assert_eq!(image.levels(0.0, 1.0, 1.0).unwrap(), image);
    let stretched = gray(3, 1, vec![51, 128, 204]).levels(0.2, 0.8, 1.0).unwrap();
    assert_eq!(stretched.as_u8().unwrap(), &[0, 128, 255]);
    image.levels(0.5, 0.5, 1.0).unwrap_err();
    image.levels(0.0, 1.0, 0.0).unwrap_err();
    let rgb = Image::from_u8(1, 1, ColorType::Rgb, vec![200, 100, 50]).unwrap();
    assert_eq!(rgb.saturate(1.0), rgb);
    let gray_out = rgb.saturate(0.0);
    let s = gray_out.as_u8().unwrap();
    assert!(s[0] == s[1] && s[1] == s[2]);
    assert_eq!(image.saturate(0.0), image);
}
