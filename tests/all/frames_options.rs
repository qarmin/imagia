//! The settings of `Decode` that apply to a picture apply to every frame of a file too.
#![cfg(all(
    feature = "gif",
    feature = "png",
    feature = "tiff",
    feature = "jpeg",
    feature = "metadata"
))]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Decode, Encode, Frame, Image, Metadata, embed_metadata, encode_frames, meta};

fn picture(seed: u8) -> Image {
    let samples = (0..5 * 3 * 3)
        .map(|i| (i as u8).wrapping_mul(5).wrapping_add(seed))
        .collect();
    Image::from_u8(5, 3, ColorType::Rgb, samples).unwrap()
}

fn animation(how: Encode) -> Vec<u8> {
    let frames: Vec<_> = [0, 70, 140]
        .map(|seed| Frame {
            image: picture(seed),
            delay_ms: 30,
        })
        .into();
    encode_frames(&frames, how, 0).unwrap()
}

fn turned_metadata() -> Metadata {
    let mut exif = meta::Exif::empty();
    exif.set(meta::Tag::ORIENTATION, 6_u16).unwrap();
    Metadata {
        exif: Some(exif.into_bytes()),
        ..Metadata::default()
    }
}

fn wide_profile() -> Vec<u8> {
    crate::icc::rgb_profile(
        [0.6097, 0.3111, 0.0195],
        [0.2053, 0.6257, 0.0609],
        [0.1492, 0.0632, 0.7446],
        &|| crate::icc::gamma(2.2),
    )
}

fn images(decode: Decode) -> Vec<Image> {
    let lazy: Vec<_> = decode
        .clone()
        .frame_iter()
        .unwrap()
        .map(|frame| frame.unwrap().image)
        .collect();
    let eager: Vec<_> = decode.frames().unwrap().into_iter().map(|frame| frame.image).collect();
    assert!(lazy == eager);
    eager
}

#[test]
fn every_frame_is_turned_upright() {
    let still = picture(9).encode(Encode::Png).unwrap();
    let jpeg = picture(9).encode(Encode::JPEG_DEFAULT).unwrap();
    for (name, plain) in [
        ("apng", animation(Encode::Png)),
        #[cfg(feature = "webp")]
        ("webp", animation(Encode::Webp)),
        ("png", still),
        ("jpeg", jpeg),
    ] {
        let bytes = embed_metadata(&plain, &turned_metadata()).unwrap();
        let stored = images(Decode::new(&bytes));
        let upright = images(Decode::new(&bytes).orient(true));
        assert_eq!(upright.len(), stored.len(), "{name}");
        for (upright, stored) in upright.iter().zip(&stored) {
            assert!(*upright == stored.rotate90(), "{name}");
        }
        let whole = Decode::new(&bytes).orient(true).run().unwrap();
        assert!(upright[0].to_color(ColorType::Rgb) == whole, "{name}");
    }
}

#[test]
fn every_frame_is_converted_to_srgb() {
    for (name, plain) in [
        ("apng", animation(Encode::Png)),
        ("tiff", picture(9).encode(Encode::Tiff).unwrap()),
        ("jpeg", picture(9).encode(Encode::JPEG_DEFAULT).unwrap()),
    ] {
        let profile = wide_profile();
        let tagged = Metadata {
            icc: Some(profile.clone()),
            ..Metadata::default()
        };
        let bytes = embed_metadata(&plain, &tagged).unwrap();
        let stored = images(Decode::new(&bytes));
        let converted = images(Decode::new(&bytes).to_srgb(true));
        for (converted, stored) in converted.iter().zip(&stored) {
            assert!(converted != stored, "{name}");
            let expected = imagia::to_srgb(stored, &profile).unwrap();
            assert!(*converted == expected, "{name}");
        }
    }
}

/// Uncompressed gray pages of 3x1 pixels, each with its orientation tag.
fn gray_pages(orientations: &[u16]) -> Vec<u8> {
    const PIXELS: [u8; 4] = [10, 20, 30, 0];
    const FIRST_PAGE: u32 = 12;
    const ENTRIES: u16 = 8;
    const PAGE_LEN: u32 = 2 + 12 * ENTRIES as u32 + 4;
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&FIRST_PAGE.to_le_bytes());
    tiff.extend_from_slice(&PIXELS);
    for (page, &orientation) in orientations.iter().enumerate() {
        tiff.extend_from_slice(&ENTRIES.to_le_bytes());
        for (tag, value) in [
            (256_u16, 3_u32),
            (257, 1),
            (258, 8),
            (259, 1),
            (262, 1),
            (273, FIRST_PAGE - PIXELS.len() as u32),
            (274, u32::from(orientation)),
            (279, 3),
        ] {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&3_u16.to_le_bytes());
            tiff.extend_from_slice(&1_u32.to_le_bytes());
            tiff.extend_from_slice(&value.to_le_bytes());
        }
        let last = page + 1 == orientations.len();
        let next = if last {
            0
        } else {
            FIRST_PAGE + (page as u32 + 1) * PAGE_LEN
        };
        tiff.extend_from_slice(&next.to_le_bytes());
    }
    tiff
}

#[test]
fn every_tiff_page_has_its_own_orientation() {
    let bytes = gray_pages(&[1, 3, 6]);
    let pages = images(Decode::new(&bytes).orient(true));
    let shown: Vec<_> = pages
        .iter()
        .map(|p| (p.width(), p.height(), p.as_u8().unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            (3, 1, &[10, 20, 30][..]),
            (3, 1, &[30, 20, 10][..]),
            (1, 3, &[10, 20, 30][..])
        ]
    );
    let stored = images(Decode::new(&bytes));
    assert!(stored.iter().all(|page| page.as_u8().unwrap() == [10, 20, 30]));
}

#[test]
fn strict_checks_the_file_before_its_frames() {
    let mut bytes = animation(Encode::Gif);
    bytes.extend_from_slice(b"trailing");
    assert_eq!(images(Decode::new(&bytes)).len(), 3);
    Decode::new(&bytes).strict(true).frames().unwrap_err();
    assert!(Decode::new(&bytes).strict(true).frame_iter().is_err());
}

#[test]
fn partial_wins_over_strict() {
    let mut png = picture(9).encode(Encode::Png).unwrap();
    let end = png.len() - 1;
    png[end] ^= 1;
    Decode::new(&png).strict(true).run().unwrap_err();
    let both = Decode::new(&png).strict(true).partial(true);
    assert_eq!(both.clone().run().unwrap(), picture(9));
    assert_eq!(images(both), [picture(9)]);
}
