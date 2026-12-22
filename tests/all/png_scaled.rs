//! A scaled PNG decode averages blocks while it reads the rows; it must equal a full decode shrunk afterwards.
#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Encode, Image, Scale, decode, decode_scaled, ops::downscale_box};

fn pattern(width: u32, height: u32, bits: u8, color: ColorType) -> Image {
    let max = u32::from(imagia::max_value(bits));
    let len = (width * height) as usize * color.channels();
    let samples = (0..len as u32)
        .map(|i| ((i.wrapping_mul(2_654_435_761) >> 7) % (max + 1)) as u16)
        .collect();
    Image::from_samples(width, height, bits, color, samples).unwrap()
}

#[test]
fn a_scaled_png_equals_the_full_decode_averaged_in_blocks() {
    let pictures = [
        (pattern(103, 67, 8, ColorType::Rgba), Encode::Png),
        (pattern(103, 67, 8, ColorType::Gray), Encode::Png),
        (pattern(41, 29, 16, ColorType::Rgb), Encode::Png),
        (pattern(37, 21, 16, ColorType::GrayAlpha), Encode::Png),
        (pattern(50, 19, 1, ColorType::Gray), Encode::Png),
        (
            pattern(64, 40, 8, ColorType::Rgb),
            Encode::PngQuantized {
                colors: 16,
                dither: false,
            },
        ),
        (pattern(45, 33, 8, ColorType::Rgba), Encode::PngInterlaced),
    ];
    for (image, how) in pictures {
        let bytes = image.encode(how).unwrap();
        let full = decode(&bytes).unwrap();
        for (scale, factor) in [(Scale::Half, 2), (Scale::Quarter, 4), (Scale::Eighth, 8)] {
            let small = decode_scaled(&bytes, scale).unwrap();
            let expected = downscale_box(&full, factor);
            let what = format!("{how:?} {:?} {}-bit at {scale:?}", image.color(), image.bits());
            assert_eq!(
                (small.width(), small.height()),
                (expected.width(), expected.height()),
                "{what}"
            );
            assert_eq!(
                (small.color(), small.bits()),
                (expected.color(), expected.bits()),
                "{what}"
            );
            assert_eq!(small.samples_u16(), expected.samples_u16(), "{what}");
        }
    }
}
