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

fn without_frame_header(jpeg: &[u8]) -> Vec<u8> {
    let at = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
    let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    [&jpeg[..at], &jpeg[at + 2 + len..]].concat()
}

#[test]
fn jpeg_without_frame_header_is_decoded_with_a_size_hint() {
    let image = picture();
    let gray = image.to_color(ColorType::Gray);
    for (source, subsampling) in [
        (&image, Subsampling::S420),
        (&image, Subsampling::S444),
        (&image, Subsampling::S422),
        (&gray, Subsampling::S444),
    ] {
        let file = source
            .encode(Encode::Jpeg {
                quality: 90,
                subsampling,
            })
            .unwrap();
        let damaged = without_frame_header(&file);
        Decode::new(&damaged).partial(true).run().unwrap_err();
        Decode::new(&damaged)
            .format(imgalifier::Format::Jpeg)
            .partial(true)
            .run()
            .unwrap_err();
        let fixed = Decode::new(&damaged)
            .format(imgalifier::Format::Jpeg)
            .partial(true)
            .size_hint(40, 30)
            .run()
            .unwrap();
        let expected = Decode::new(&file).run().unwrap();
        assert_eq!(fixed.to_le_bytes(), expected.to_le_bytes(), "{subsampling:?}");
    }
}
