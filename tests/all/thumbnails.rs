//! `thumbnail_image`, `thumbnail_file`, `decode_file` and `read_file`.

#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Image, Subsampling};

fn exif_with_orientation(value: u16) -> Vec<u8> {
    let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    exif.extend_from_slice(&value.to_le_bytes());
    exif.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    exif
}

fn jpeg(width: u32, height: u32, orientation: Option<u16>) -> Vec<u8> {
    let samples = (0..width * height * 3).map(|i| (i % 251) as u8).collect();
    let image = Image::from_u8(width, height, ColorType::Rgb, samples).unwrap();
    let bytes = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    match orientation {
        None => bytes,
        Some(value) => imagia::embed_metadata(
            &bytes,
            &imagia::Metadata {
                exif: Some(exif_with_orientation(value)),
                ..Default::default()
            },
        )
        .unwrap(),
    }
}

#[test]
fn thumbnail_fits_and_reports_the_original_size() {
    let thumb = imagia::thumbnail_image(&jpeg(256, 128, None), 64, 64).unwrap();
    assert_eq!((thumb.image.width(), thumb.image.height()), (64, 32));
    assert_eq!((thumb.original_width, thumb.original_height), (256, 128));
}

#[test]
fn thumbnail_is_upright_and_never_enlarged() {
    let thumb = imagia::thumbnail_image(&jpeg(256, 128, Some(6)), 64, 64).unwrap();
    assert_eq!((thumb.image.width(), thumb.image.height()), (32, 64));
    assert_eq!((thumb.original_width, thumb.original_height), (128, 256));
    let small = imagia::thumbnail_image(&jpeg(20, 10, None), 64, 64).unwrap();
    assert_eq!((small.image.width(), small.image.height()), (20, 10));
    imagia::thumbnail_image(&jpeg(20, 10, None), 0, 64).unwrap_err();
}

#[test]
fn files_are_read_with_a_size_limit_and_the_path_in_errors() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/thumbnails");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.jpg");
    std::fs::write(&path, jpeg(32, 16, None)).unwrap();
    let image = imagia::decode_file(&path).unwrap();
    assert_eq!((image.width(), image.height()), (32, 16));
    let thumb = imagia::thumbnail_file(&path, 16, 16).unwrap();
    assert_eq!(thumb.image.width(), 16);
    assert!(matches!(
        imagia::read_file(&path, 10),
        Err(imagia::Error::LimitExceeded { what: "file size", .. })
    ));
    let broken = dir.join("broken.jpg");
    std::fs::write(&broken, b"not an image").unwrap();
    let error = imagia::decode_file(&broken).unwrap_err().to_string();
    assert!(error.contains("broken.jpg"), "{error}");
    let kind = imagia::decode_file(&broken).unwrap_err().kind();
    assert_ne!(kind, imagia::ErrorKind::Io);
    let missing = imagia::decode_file(dir.join("missing.jpg")).unwrap_err().to_string();
    assert!(missing.contains("missing.jpg"), "{missing}");
    assert_eq!(
        imagia::decode_file(dir.join("missing.jpg")).unwrap_err().kind(),
        imagia::ErrorKind::Io
    );
    let io: imagia::Error = std::io::Error::other("x").into();
    assert_eq!(io.kind(), imagia::ErrorKind::Io);
}

fn solid_jpeg(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let samples = (0..width * height).flat_map(|_| rgb).collect();
    Image::from_u8(width, height, ColorType::Rgb, samples)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap()
}

/// A TIFF block with the orientation in IFD0 and `thumbnail` as the IFD1 JPEG.
fn exif_with_thumbnail(orientation: u16, thumbnail: &[u8]) -> Vec<u8> {
    const IFD1: u32 = 26;
    const DATA: u32 = 56;
    let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    exif.extend_from_slice(&orientation.to_le_bytes());
    exif.extend_from_slice(&[0, 0]);
    exif.extend_from_slice(&IFD1.to_le_bytes());
    exif.extend_from_slice(&2u16.to_le_bytes());
    for (tag, value) in [(0x0201u16, DATA), (0x0202, thumbnail.len() as u32)] {
        exif.extend_from_slice(&tag.to_le_bytes());
        exif.extend_from_slice(&[4, 0, 1, 0, 0, 0]);
        exif.extend_from_slice(&value.to_le_bytes());
    }
    exif.extend_from_slice(&[0, 0, 0, 0]);
    assert_eq!(exif.len(), DATA as usize);
    exif.extend_from_slice(thumbnail);
    exif
}

fn photo_with_thumbnail(orientation: u16, thumb: (u32, u32)) -> Vec<u8> {
    let embedded = solid_jpeg(thumb.0, thumb.1, [0, 0, 255]);
    imagia::embed_metadata(
        &solid_jpeg(400, 300, [255, 0, 0]),
        &imagia::Metadata {
            exif: Some(exif_with_thumbnail(orientation, &embedded)),
            ..Default::default()
        },
    )
    .unwrap()
}

fn is_blue(image: &Image) -> bool {
    let rgba = image.clone().into_rgba8();
    let px = &rgba[..3];
    px[2] > 200 && px[0] < 50
}

#[test]
fn a_big_enough_exif_thumbnail_of_the_same_shape_is_used_upright() {
    let thumb = imagia::thumbnail_image(&photo_with_thumbnail(1, (160, 120)), 128, 128).unwrap();
    assert_eq!((thumb.image.width(), thumb.image.height()), (128, 96));
    assert_eq!((thumb.original_width, thumb.original_height), (400, 300));
    assert!(is_blue(&thumb.image), "the embedded picture is used");

    let turned = imagia::thumbnail_image(&photo_with_thumbnail(6, (160, 120)), 128, 128).unwrap();
    assert_eq!((turned.image.width(), turned.image.height()), (96, 128));
    assert!(is_blue(&turned.image));

    let too_small = imagia::thumbnail_image(&photo_with_thumbnail(1, (160, 120)), 256, 256).unwrap();
    assert!(
        !is_blue(&too_small.image),
        "a thumbnail smaller than asked is not enlarged"
    );
    let padded = imagia::thumbnail_image(&photo_with_thumbnail(1, (160, 90)), 128, 128).unwrap();
    assert!(!is_blue(&padded.image), "a thumbnail of another shape has bars");
}

/// The centre of a thumbnail of `encoded` (a flat picture) with and without the wide gamut profile embedded, and the
/// untagged one converted by hand.
fn tagged_and_untagged_centres(encoded: &[u8]) -> [Vec<u8>; 3] {
    let wide = crate::icc::rgb_profile(
        [0.6097, 0.3111, 0.0195],
        [0.2053, 0.6257, 0.0609],
        [0.1492, 0.0632, 0.7446],
        &|| crate::icc::gamma(2.2),
    );
    let tagged = imagia::embed_metadata(
        encoded,
        &imagia::Metadata {
            icc: Some(wide.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    let untouched = imagia::thumbnail_image(encoded, 32, 32)
        .unwrap()
        .image
        .to_color(ColorType::Rgb);
    let converted = imagia::thumbnail_image(&tagged, 32, 32)
        .unwrap()
        .image
        .to_color(ColorType::Rgb);
    let expected = imagia::to_srgb(&untouched, &wide).unwrap();
    let centre = |image: &Image| image.as_u8().unwrap()[(16 * 32 + 16) * 3..][..3].to_vec();
    [centre(&converted), centre(&expected), centre(&untouched)]
}

fn flat_picture() -> Image {
    Image::from_u8(128, 128, ColorType::Rgb, [40u8, 160, 60].repeat(128 * 128)).unwrap()
}

#[test]
fn a_thumbnail_of_a_wide_gamut_photo_is_converted_to_srgb() {
    let plain = flat_picture()
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let [converted, expected, untouched] = tagged_and_untagged_centres(&plain);
    assert_eq!(converted, expected);
    assert_ne!(converted, untouched);
}

#[test]
fn the_profile_of_a_picture_with_alpha_is_applied_once() {
    let plain = Image::from_u8(128, 128, ColorType::Rgba, [40u8, 160, 60, 255].repeat(128 * 128))
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let [converted, expected, untouched] = tagged_and_untagged_centres(&plain);
    assert_eq!(converted, expected);
    assert_ne!(converted, untouched);
}

#[cfg(all(feature = "avif", feature = "avif-encode"))]
#[test]
fn an_avif_thumbnail_is_converted_too() {
    let plain = flat_picture()
        .encode(Encode::Avif {
            quality: 90,
            speed: 10,
            alpha_quality: 90,
            bits: 8,
        })
        .unwrap();
    let [converted, expected, untouched] = tagged_and_untagged_centres(&plain);
    assert_eq!(converted, expected);
    assert_ne!(converted, untouched);
}

#[test]
fn a_cmyk_jpeg_thumbnail_goes_through_its_profile() {
    let inks = [20u8, 140, 200, 30];
    let plain = imagia::encode_jpeg_cmyk(256, 256, &inks.repeat(256 * 256), 95, false).unwrap();
    let profile = crate::icc::profile(*b"CMYK", &[(b"A2B0", crate::icc::lut16_cmyk())]);
    let tagged = imagia::embed_metadata(
        &plain,
        &imagia::Metadata {
            icc: Some(profile.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    let wide: Vec<u16> = inks.iter().map(|&v| u16::from(v)).collect();
    let expected = imagia::cmyk_to_srgb(1, 1, 8, &wide, &profile).unwrap();
    let expected = expected.as_u8().unwrap();
    let centre = |bytes: &[u8]| {
        let image = imagia::thumbnail_image(bytes, 32, 32)
            .unwrap()
            .image
            .to_color(ColorType::Rgb);
        image.as_u8().unwrap()[(16 * 32 + 16) * 3..][..3].to_vec()
    };
    let converted = centre(&tagged);
    assert!(
        converted.iter().zip(expected).all(|(&a, &b)| a.abs_diff(b) <= 3),
        "{converted:?} {expected:?}"
    );
    assert_ne!(converted, centre(&plain));
}

/// Formats whose size is known only after decoding are decoded once and shrunk; the thumbnail must still fit and
/// report the picture's size.
#[cfg(all(feature = "gif", feature = "bmp", feature = "qoi", feature = "webp"))]
#[test]
fn formats_without_a_size_header_are_shrunk_from_one_decode() {
    let samples = (0..300 * 200 * 3).map(|i| (i % 253) as u8).collect();
    let image = Image::from_u8(300, 200, ColorType::Rgb, samples).unwrap();
    let frame = imagia::Frame {
        image: image.clone(),
        delay_ms: 100,
    };
    let animated = imagia::encode_frames(&[frame.clone(), frame], Encode::Webp, 0).unwrap();
    for bytes in [
        image.encode(Encode::Gif).unwrap(),
        image.encode(Encode::Bmp).unwrap(),
        image.encode(Encode::Qoi).unwrap(),
        animated,
    ] {
        let thumb = imagia::thumbnail_image(&bytes, 64, 64).unwrap();
        assert_eq!((thumb.image.width(), thumb.image.height()), (64, 43));
        assert_eq!((thumb.original_width, thumb.original_height), (300, 200));
    }
}
