//! HEIF files written with a JPEG item read back through the HEIF decoder.

#![cfg(feature = "heif")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Encode, Format, Image, Subsampling};

#[test]
fn jpeg_item_round_trips_within_jpeg_error() {
    let (w, h) = (48u32, 32u32);
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            samples.extend_from_slice(&[(x * 5) as u8, (y * 7) as u8, 128]);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgb, samples).unwrap();
    let bytes = image
        .encode(Encode::HeifJpeg {
            quality: 95,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Heif));
    let back = imgalifier::decode(&bytes).unwrap();
    assert_eq!((back.width(), back.height()), (w, h));
    let (a, b) = (image.to_color(ColorType::Rgb), back.to_color(ColorType::Rgb));
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    let worst = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
    assert!(worst <= 12, "worst channel error {worst}");
}

#[test]
fn uncompressed_item_is_lossless() {
    for (color, bits) in [(ColorType::Rgb, 8u8), (ColorType::Rgba, 8), (ColorType::Gray, 8)] {
        let (w, h) = (13u32, 9u32);
        let n = color.channels();
        let data: Vec<u8> = (0..(w * h) as usize * n).map(|i| (i * 7 % 251) as u8).collect();
        let image = Image::from_u8(w, h, color, data).unwrap();
        let bytes = image.encode(Encode::HeifUncompressed).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Heif));
        let back = imgalifier::decode(&bytes).unwrap();
        assert_eq!(
            back.to_color(ColorType::Rgba),
            image.to_color(ColorType::Rgba),
            "{color:?} {bits}"
        );
    }
}
