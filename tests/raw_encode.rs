//! DNG files written by `Encode::Dng` read back by the raw decoder.

#![cfg(feature = "raw")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Encode, Format, Image};

#[test]
fn flat_gray_dng_decodes_to_a_similar_gray() {
    let (w, h) = (32u32, 24u32);
    let image = Image::from_u8(w, h, ColorType::Rgb, vec![128; (w * h * 3) as usize]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Raw));
    let back = imgalifier::decode(&bytes).unwrap();
    assert!(back.width() <= w && back.height() <= h && back.width() >= w - 16);
    let samples = back.samples_u16();
    let mean = samples.iter().map(|&v| u64::from(v)).sum::<u64>() / samples.len() as u64;
    assert!(mean > 8000 && mean < 60000, "mean {mean}");
}

#[test]
fn raw_preview_and_orient_fall_back_to_developing_without_an_embedded_picture() {
    let image = Image::from_u8(32, 24, ColorType::Rgb, vec![90; 32 * 24 * 3]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    let plain = imgalifier::decode(&bytes).unwrap();
    let with_options = imgalifier::Decode::new(&bytes)
        .raw_preview(true)
        .orient(true)
        .run()
        .unwrap();
    assert_eq!(plain, with_options);
}
