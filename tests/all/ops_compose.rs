//! Filled images, pasting, nearest neighbour resizing, free rotation, compositing, levels and saturation; saving by extension.
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Image};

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
    assert_eq!(image.rotate(450.0, &[0]).unwrap(), image.rotate90());
    assert_eq!(image.rotate(-540.0, &[0]).unwrap(), image.rotate180());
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

#[test]
fn filled_repeats_the_pixel_and_checks_its_channels() {
    let image = Image::filled(2, 1, 8, ColorType::Rgb, &[255, 128, 0]).unwrap();
    assert_eq!(image.as_u8().unwrap(), [255, 128, 0, 255, 128, 0]);
    let deep = Image::filled(1, 1, 12, ColorType::GrayAlpha, &[4095, 7]).unwrap();
    assert_eq!(deep.as_u16().unwrap(), [4095, 7]);
    Image::filled(1, 1, 8, ColorType::Rgb, &[1, 2]).unwrap_err();
}

#[test]
fn paste_replaces_samples_in_place_and_clips() {
    let mut base = gray(4, 3, vec![0; 12]);
    let tile = gray(2, 2, vec![1, 2, 3, 4]);
    base.paste(&tile, 1, 1).unwrap();
    assert_eq!(base.as_u8().unwrap(), [0, 0, 0, 0, 0, 1, 2, 0, 0, 3, 4, 0]);
    base.paste(&tile, -1, -1).unwrap();
    assert_eq!(&base.as_u8().unwrap()[..2], [4, 0]);
    base.paste(&tile, 3, 2).unwrap();
    assert_eq!(base.as_u8().unwrap()[11], 1);
    base.paste(&tile, 10, 10).unwrap();
    let mut deep = Image::filled(3, 1, 16, ColorType::Gray, &[0]).unwrap();
    deep.paste(&Image::filled(1, 1, 16, ColorType::Gray, &[65535]).unwrap(), 2, 0)
        .unwrap();
    assert_eq!(deep.as_u16().unwrap(), [0, 0, 65535]);
    base.paste(&Image::filled(1, 1, 8, ColorType::Rgb, &[0, 0, 0]).unwrap(), 0, 0)
        .unwrap_err();
}

#[cfg(feature = "png")]
#[test]
fn save_picks_the_encoder_by_extension() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/ops_compose");
    std::fs::create_dir_all(&dir).unwrap();
    let image = Image::filled(3, 2, 8, ColorType::Rgb, &[10, 20, 30]).unwrap();
    let path = dir.join("saved.PNG");
    image.save(&path).unwrap();
    let back = imagia::decode_file(&path).unwrap();
    assert_eq!(back.as_u8(), image.as_u8());
    assert_eq!(
        imagia::info(&std::fs::read(&path).unwrap()).unwrap().format,
        imagia::Format::Png
    );
    image.save(dir.join("no_extension")).unwrap_err();
    image.save(dir.join("unknown.zzz")).unwrap_err();
}

#[test]
fn blend_over_in_place_matches_composite_over_for_every_layout() {
    let mut top = Image::filled_rgba8(3, 3, [200, 100, 0, 128]).unwrap();
    top.put_pixel8(1, 1, [0, 0, 0, 255]).unwrap();
    top.put_pixel8(0, 0, [9, 9, 9, 0]).unwrap();
    let rgba = Image::filled_rgba8(4, 4, [10, 20, 30, 255]).unwrap();
    let mut in_place = rgba.clone();
    in_place.blend_over(&top, 2, -1).unwrap();
    assert_eq!(in_place, rgba.composite_over(&top, 2, -1).unwrap());
    assert_eq!(in_place.pixel8(2, 0), Some([105, 60, 15, 255]));
    assert_eq!(in_place.pixel8(3, 0), Some([0, 0, 0, 255]));
    assert_eq!(in_place.pixel8(0, 0), Some([10, 20, 30, 255]));
    let mut transparent = Image::filled_rgba8(2, 1, [0, 0, 0, 0]).unwrap();
    transparent
        .blend_over(&Image::filled_rgba8(1, 1, [50, 60, 70, 128]).unwrap(), 0, 0)
        .unwrap();
    assert_eq!(transparent.pixel8(0, 0), Some([50, 60, 70, 128]));
    let mut rgb = Image::from_u8(2, 2, ColorType::Rgb, vec![0; 12]).unwrap();
    rgb.blend_over(&top, 0, 0).unwrap();
    assert_eq!(rgb.color(), ColorType::Rgb);
    let wide = Image::from_samples(1, 1, 16, ColorType::Rgba, vec![0, 0, 0, 65535]).unwrap();
    rgb.blend_over(&wide, 0, 0).unwrap_err();
}

#[test]
fn dimensions_and_put_pixel8() {
    let mut gray = gray(3, 2, vec![0; 6]);
    assert_eq!(gray.dimensions(), (3, 2));
    gray.put_pixel8(2, 1, [255, 255, 255, 255]).unwrap();
    assert_eq!(gray.pixel8(2, 1), Some([255, 255, 255, 255]));
    gray.put_pixel8(3, 0, [0; 4]).unwrap_err();
    let mut wide = Image::from_samples(1, 1, 16, ColorType::Rgb, vec![0; 3]).unwrap();
    wide.put_pixel8(0, 0, [255, 0, 128, 7]).unwrap();
    assert_eq!(wide.samples_u16(), vec![65535, 0, 32896]);
}

#[test]
fn rotate_expand_grows_the_canvas_to_the_bounding_box() {
    let image = gray(10, 4, vec![200; 40]);
    assert_eq!(image.rotate_expand(0.0, &[0]).unwrap(), image);
    let turned = image.rotate_expand(90.0, &[0]).unwrap();
    assert_eq!((turned.width(), turned.height()), (4, 10));
    assert_eq!(turned, image.rotate90());
    let slanted = image.rotate_expand(30.0, &[7]).unwrap();
    assert_eq!((slanted.width(), slanted.height()), (11, 9));
    assert_eq!(slanted.pixel8(5, 4).unwrap()[0], 200);
    assert_eq!(slanted.pixel8(0, 0).unwrap()[0], 7);
    image.rotate_expand(f32::NAN, &[0]).unwrap_err();
}

#[test]
fn rotate_on_stored_u8_samples_matches_the_u16_path() {
    let values: Vec<u8> = (0..7 * 5 * 3).map(|i| (i * 37 % 251) as u8).collect();
    let narrow = Image::from_u8(7, 5, ColorType::Rgb, values.clone()).unwrap();
    let wide = Image::from_u16(7, 5, 16, ColorType::Rgb, values.iter().map(|&v| u16::from(v)).collect()).unwrap();
    let a = narrow.rotate(33.0, &[9, 8, 7]).unwrap();
    let b = wide.rotate(33.0, &[9, 8, 7]).unwrap();
    let widened: Vec<u16> = a.as_u8().unwrap().iter().map(|&v| u16::from(v)).collect();
    assert_eq!(widened, b.as_u16().unwrap());
}

#[cfg(feature = "gif")]
#[test]
fn gif_encode_thresholds_partial_alpha() {
    use imagia::{Decode, Encode};
    let image = Image::from_u8(2, 1, ColorType::Rgba, vec![10, 20, 30, 200, 40, 50, 60, 100]).unwrap();
    let bytes = image.encode(Encode::Gif).unwrap();
    let decoded = Decode::new(&bytes).run().unwrap();
    let rgba = decoded.into_rgba8();
    assert_eq!(rgba[3], 255);
    assert_eq!(rgba[7], 0);
}

#[test]
fn positions_at_the_end_of_the_range_are_outside_the_canvas() {
    let mut base = Image::filled_rgba8(2, 2, [1, 2, 3, 255]).unwrap();
    let top = Image::filled_rgba8(2, 2, [9, 9, 9, 128]).unwrap();
    let before = base.clone();
    for (x, y) in [(i64::MAX, 0), (0, i64::MAX), (i64::MIN, 0), (0, i64::MIN)] {
        base.paste(&top, x, y).unwrap();
        base.blend_over(&top, x, y).unwrap();
        assert_eq!(base, before);
    }
}
