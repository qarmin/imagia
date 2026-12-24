//! HEIF files written with a JPEG item read back through the HEIF decoder.

#![cfg(feature = "heif")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Format, Image, Subsampling};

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
    let back = imagia::decode(&bytes).unwrap();
    assert_eq!((back.width(), back.height()), (w, h));
    let (a, b) = (image.to_color(ColorType::Rgb), back.to_color(ColorType::Rgb));
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    let worst = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
    assert!(worst <= 12, "worst channel error {worst}");
}

#[test]
fn uncompressed_item_is_lossless() {
    let colors = [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba];
    for (color, bits) in colors.into_iter().flat_map(|c| [(c, 8u8), (c, 16)]) {
        let (w, h) = (13u32, 9u32);
        let step = if bits == 8 { 7 } else { 139 };
        let samples = (0..(w * h) as usize * color.channels())
            .map(|i| (i * step) as u16 & (u16::MAX >> (16 - bits)))
            .collect();
        let image = Image::from_samples(w, h, bits, color, samples).unwrap();
        let bytes = image.encode(Encode::HeifUncompressed).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Heif));
        let back = imagia::decode(&bytes).unwrap();
        assert_eq!(back, image, "{color:?} {bits}");
        let info = imagia::info(&bytes).unwrap();
        assert_eq!((info.bits, info.channels), (bits, color.channels()), "{color:?} {bits}");
    }
}
