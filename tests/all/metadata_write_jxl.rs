//! `embed_metadata` for JPEG XL: a bare codestream is wrapped into a container, boxes are replaced, pixels stay.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Encode, Image, Metadata, decode, embed_metadata, metadata};

#[test]
fn exif_and_xmp_are_written_into_jpeg_xl() {
    let data: Vec<u8> = (0..24 * 16 * 3).map(|i| (i * 13 % 251) as u8).collect();
    let image = Image::from_u8(24, 16, ColorType::Rgb, data).unwrap();
    let file = image.encode(Encode::Jxl).unwrap();
    let mut exif = b"II*\0\x08\0\0\0".to_vec();
    exif.extend_from_slice(&[1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    let meta = Metadata {
        exif: Some(exif),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let with = embed_metadata(&file, &meta).unwrap();
    let back = metadata(&with).unwrap();
    assert_eq!(back.exif, meta.exif);
    assert_eq!(back.xmp, meta.xmp);
    assert_eq!(decode(&with).unwrap(), decode(&file).unwrap());

    let replaced = Metadata {
        xmp: Some(b"<other/>".to_vec()),
        ..Metadata::default()
    };
    let again = embed_metadata(&with, &replaced).unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!(back.exif, meta.exif);
    assert_eq!(back.xmp, replaced.xmp);
    assert_eq!(again.windows(4).filter(|w| w == b"xml ").count(), 1);
    assert_eq!(decode(&again).unwrap(), decode(&file).unwrap());
}
