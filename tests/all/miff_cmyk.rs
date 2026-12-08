//! MIFF CMYK and CMYKA files built by hand (ImageMagick convention: 0 is no ink), not compiled yet.
#![cfg(feature = "miff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode, Image};

fn header(channels: u32, depth: u32, alpha: bool) -> Vec<u8> {
    format!(
        "id=ImageMagick version=1.0\nclass=DirectClass colors=0 alpha-trait={}\nnumber-channels={channels} number-meta-channels=0\ncolumns=3 rows=1 depth={depth}\ntype=ColorSeparation\ncolorspace=CMYK\n:\x1a",
        if alpha { "Blend" } else { "Undefined" }
    )
    .into_bytes()
}

#[test]
fn cmyk_8_bit_becomes_rgb() {
    let mut file = header(4, 8, false);
    file.extend_from_slice(&[0, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255]);
    let image = Decode::new(&file).run().unwrap();
    let expected = Image::from_u8(3, 1, ColorType::Rgb, vec![255, 255, 255, 0, 255, 255, 0, 0, 0]).unwrap();
    assert_eq!(image, expected);
}

#[test]
fn cmyka_16_bit_keeps_alpha() {
    let mut file = header(5, 16, true);
    for px in [
        [0u16, 0, 0, 0, 40000],
        [65535, 65535, 65535, 0, 1],
        [0, 0, 0, 65535, 65535],
    ] {
        for v in px {
            file.extend_from_slice(&v.to_be_bytes());
        }
    }
    let image = Decode::new(&file).run().unwrap();
    let expected = Image::from_samples(
        3,
        1,
        16,
        ColorType::Rgba,
        vec![65535, 65535, 65535, 40000, 0, 0, 0, 1, 0, 0, 0, 65535],
    )
    .unwrap();
    assert_eq!(image, expected);
}

#[test]
fn half_ink_with_black_key_is_scaled() {
    let mut file = header(4, 8, false);
    file.extend_from_slice(&[0, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0]);
    let image = Decode::new(&file).run().unwrap();
    assert_eq!(&image.to_le_bytes()[..3], [127, 127, 127]);
}
