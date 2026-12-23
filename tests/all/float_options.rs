//! The options of `Decode` that `run_float` has to follow like `run`.

use imagia::{
    ColorType, Decode, EncodeFloat, FloatImage, Image, Metadata,
    meta::{Exif, Tag},
    ops::Orientation,
};

fn wide_range() -> FloatImage {
    FloatImage::new(3, 2, ColorType::Gray, vec![-1.0, 0.5, 2.0, 3.0, 4.5, 6.0]).unwrap()
}

fn turned(file: &[u8], orientation: u16) -> Vec<u8> {
    let mut exif = Exif::empty();
    exif.set(Tag::ORIENTATION, orientation).unwrap();
    let metadata = Metadata {
        exif: Some(exif.into_bytes()),
        ..Metadata::default()
    };
    imagia::embed_metadata(file, &metadata).unwrap()
}

#[test]
fn float_pictures_are_turned_like_integer_ones() {
    let stored = wide_range();
    let tiff = stored.encode(EncodeFloat::Tiff).unwrap();
    let file = turned(&tiff, 6);
    assert_eq!(Decode::new(&file).run_float().unwrap().data(), stored.data());
    let upright = Decode::new(&file).orient(true).run_float().unwrap();
    assert_eq!((upright.width(), upright.height()), (2, 3));
    assert_eq!(upright.data(), [3.0, -1.0, 4.5, 0.5, 6.0, 2.0]);

    let samples: Vec<u8> = (0..6).map(|i| i * 50).collect();
    let integers = Image::from_u8(3, 2, ColorType::Gray, samples).unwrap();
    let floats = FloatImage::from_image(&integers);
    for value in 1..=8 {
        let orientation = Orientation::from_exif(value).unwrap();
        assert_eq!(
            floats.apply_orientation(orientation).to_image(8).unwrap(),
            integers.apply_orientation(orientation),
            "orientation {value}"
        );
    }
}

#[cfg(feature = "png")]
#[test]
fn integer_formats_are_turned_and_scaled_by_their_maximum() {
    let samples = vec![0, 51, 102, 153, 204, 255];
    let image = Image::from_u8(3, 2, ColorType::Gray, samples).unwrap();
    let file = turned(&image.encode(imagia::Encode::Png).unwrap(), 3);
    let upright = Decode::new(&file).orient(true).run_float().unwrap();
    for (sample, expected) in upright.data().iter().zip([1.0, 0.8, 0.6, 0.4, 0.2, 0.0]) {
        assert!((sample - expected).abs() < 1e-6, "{sample} instead of {expected}");
    }
}

#[cfg(feature = "hdr")]
#[test]
fn strict_refuses_a_float_file_with_trailing_data() {
    let mut file = wide_range().encode(EncodeFloat::Hdr).unwrap();
    Decode::new(&file).strict(true).run_float().unwrap();
    file.extend_from_slice(b"trailing");
    Decode::new(&file).run_float().unwrap();
    Decode::new(&file).strict(true).run_float().unwrap_err();
    Decode::new(&file).strict(true).partial(true).run_float().unwrap();
}
