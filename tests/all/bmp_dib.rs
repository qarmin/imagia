//! Bare DIBs (a bitmap without the 14-byte file header, as `.dib` files and the clipboard hold it).
#![cfg(feature = "bmp")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Encode, Format, Image, decode, info};

fn picture(color: ColorType) -> Image {
    let (w, h) = (23u32, 11u32);
    let samples = (0..w * h * color.channels() as u32)
        .map(|i| (i * 37 % 251) as u8)
        .collect();
    Image::from_u8(w, h, color, samples).unwrap()
}

#[test]
fn bare_dibs_are_detected_and_decode_like_the_bmp() {
    for (color, how) in [
        (ColorType::Rgb, Encode::Bmp),
        (ColorType::Rgba, Encode::Bmp),
        (ColorType::Gray, Encode::Bmp),
        (ColorType::Rgb, Encode::BmpPalette),
        (ColorType::Gray, Encode::BmpRle),
    ] {
        let bmp = picture(color).encode(how).unwrap();
        let dib = &bmp[14..];
        assert_eq!(Format::detect(dib), Some(Format::Bmp), "{how:?}");
        assert_eq!(decode(dib).unwrap(), decode(&bmp).unwrap(), "{how:?}");
        assert_eq!(info(dib).unwrap().width, 23);
    }
}

#[test]
fn random_data_starting_like_a_dib_header_is_not_one() {
    let mut data = vec![40, 0, 0, 0, 5, 0, 0, 0, 5, 0, 0, 0, 1, 0, 7, 0];
    data.resize(64, 7);
    assert_ne!(Format::detect(&data), Some(Format::Bmp));
}
