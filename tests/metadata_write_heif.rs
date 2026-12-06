//! `embed_metadata` for HEIF: items are added or replaced, the pixels and the existing items stay readable.
#![cfg(feature = "heif")]
#![allow(clippy::unwrap_used)]

use imgalifier::{Cicp, ColorType, Encode, Image, Metadata, Subsampling, decode, embed_metadata, metadata};

fn file() -> Vec<u8> {
    let data: Vec<u8> = (0..32 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(32, 24, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::HeifJpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap()
}

#[test]
fn exif_and_xmp_are_written_and_replaced() {
    let file = file();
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
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><other/></x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let again = embed_metadata(&with, &replaced).unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!(back.exif, meta.exif);
    assert_eq!(back.xmp, replaced.xmp);
    assert_eq!(decode(&again).unwrap(), decode(&file).unwrap());
}

#[test]
fn nothing_to_write_is_a_copy() {
    let file = file();
    assert_eq!(embed_metadata(&file, &Metadata::default()).unwrap(), file);
}

#[test]
fn icc_profile_is_added_and_replaced() {
    let file = file();
    let profile: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
    let with = embed_metadata(
        &file,
        &Metadata {
            icc: Some(profile.clone()),
            ..Metadata::default()
        },
    )
    .unwrap();
    assert_eq!(metadata(&with).unwrap().icc, Some(profile));
    assert_eq!(decode(&with).unwrap(), decode(&file).unwrap());
    let other = vec![9u8; 200];
    let again = embed_metadata(
        &with,
        &Metadata {
            icc: Some(other.clone()),
            exif: Some(b"MM\0*\0\0\0\x08\0\0\0\0\0\0".to_vec()),
            ..Metadata::default()
        },
    )
    .unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!(back.icc, Some(other));
    assert!(back.exif.is_some());
    assert_eq!(decode(&again).unwrap(), decode(&file).unwrap());
}

#[test]
fn cicp_is_written_and_replaced_next_to_the_icc_profile() {
    let file = file();
    let first = Cicp {
        primaries: 1,
        transfer: 13,
        matrix: 6,
        full_range: true,
    };
    let with = embed_metadata(
        &file,
        &Metadata {
            cicp: Some(first),
            icc: Some(vec![5u8; 120]),
            ..Metadata::default()
        },
    )
    .unwrap();
    let back = metadata(&with).unwrap();
    assert_eq!((back.cicp, back.icc), (Some(first), Some(vec![5u8; 120])));

    let second = Cicp {
        primaries: 9,
        transfer: 16,
        matrix: 9,
        full_range: false,
    };
    let again = embed_metadata(
        &with,
        &Metadata {
            cicp: Some(second),
            ..Metadata::default()
        },
    )
    .unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!((back.cicp, back.icc), (Some(second), Some(vec![5u8; 120])));
}
