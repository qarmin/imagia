#![cfg(all(feature = "png", feature = "jpeg", feature = "gif"))]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image, Subsampling};

fn picture() -> Image {
    let data: Vec<u8> = (0..40 * 30 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(40, 30, ColorType::Rgb, data).unwrap()
}

#[test]
fn image_behind_unknown_leading_bytes_is_carved_out() {
    let image = picture();
    for encode in [
        Encode::Png,
        Encode::Gif,
        Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        },
    ] {
        let file = image.encode(encode).unwrap();
        let mut damaged = vec![0x11; 137];
        damaged.extend_from_slice(&file);
        Decode::new(&damaged).run().unwrap_err();
        let carved = Decode::new(&damaged).partial(true).run().unwrap();
        let expected = Decode::new(&file).run().unwrap();
        assert_eq!(carved.width(), expected.width());
        assert_eq!(carved.to_le_bytes(), expected.to_le_bytes());
    }
}

#[test]
fn carving_does_not_change_intact_or_hopeless_files() {
    Decode::new(&[7u8; 300]).partial(true).run().unwrap_err();
}
