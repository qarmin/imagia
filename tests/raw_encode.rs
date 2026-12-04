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
