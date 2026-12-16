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
