//! `embed_metadata`: what `metadata` reads back, and the pixels are untouched.
#![cfg(all(feature = "jpeg", feature = "png", feature = "webp", feature = "tiff"))]
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Encode, EncodeOptions, Image, Metadata, Subsampling, decode, embed_metadata, metadata, read_exif,
};

fn exif() -> Vec<u8> {
    let mut v = b"II*\0\x08\0\0\0".to_vec();
    v.extend_from_slice(&[1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    v
}

#[test]
fn metadata_is_written_into_jpeg_png_and_webp() {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    let image = Image::from_u8(40, 24, ColorType::Rgb, data).unwrap();
    let meta = Metadata {
        exif: Some(exif()),
        icc: Some((0..150_000u32).map(|i| (i * 7) as u8).collect()),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let files = [
        image
            .encode(Encode::Jpeg {
                quality: 90,
                subsampling: Subsampling::S444,
            })
            .unwrap(),
        image.encode(Encode::Png).unwrap(),
        image.encode(Encode::Webp).unwrap(),
        image.encode(Encode::WebpLossy { quality: 80 }).unwrap(),
    ];
    for (n, file) in files.iter().enumerate() {
        let small = Metadata {
            icc: Some(vec![1, 2, 3, 4, 5]),
            ..meta.clone()
        };
        for wanted in [&meta, &small] {
            let with = embed_metadata(file, wanted).unwrap();
            let back = metadata(&with).unwrap();
            assert_eq!(back.exif, wanted.exif, "file {n}");
            assert_eq!(back.icc, wanted.icc, "file {n}");
            assert_eq!(back.xmp, wanted.xmp, "file {n}");
            assert!(back.orientation.is_some(), "file {n}");
            assert_eq!(decode(&with).unwrap(), decode(file).unwrap(), "file {n}");
        }
    }
}

#[test]
fn replacing_keeps_one_copy() {
    let image = Image::from_u8(8, 8, ColorType::Gray, vec![5; 64]).unwrap();
    let png = image.encode(Encode::Png).unwrap();
    let once = embed_metadata(
        &png,
        &Metadata {
            exif: Some(exif()),
            ..Metadata::default()
        },
    )
    .unwrap();
    let twice = embed_metadata(
        &once,
        &Metadata {
            exif: Some(exif()),
            ..Metadata::default()
        },
    )
    .unwrap();
    assert_eq!(once, twice);
    embed_metadata(&[1, 2, 3], &Metadata::default()).unwrap_err();
}

#[test]
fn encode_with_metadata_is_encode_plus_embed() {
    let image = Image::from_u8(8, 8, ColorType::Rgb, vec![50; 8 * 8 * 3]).unwrap();
    let meta = Metadata {
        exif: Some(exif()),
        ..Metadata::default()
    };
    let bytes = image
        .encode_with(
            Encode::Png,
            &EncodeOptions {
                metadata: Some(meta.clone()),
            },
        )
        .unwrap();
    assert_eq!(metadata(&bytes).unwrap().exif, meta.exif);
    image
        .encode_with(Encode::Bmp, &EncodeOptions { metadata: Some(meta) })
        .unwrap_err();
}

#[cfg(feature = "tiff")]
#[test]
fn icc_and_xmp_are_written_into_tiff() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let tiff = image.encode(Encode::Tiff).unwrap();
    let meta = Metadata {
        icc: Some(vec![9; 301]),
        xmp: Some(b"<xmp/>".to_vec()),
        ..Metadata::default()
    };
    let with = embed_metadata(&tiff, &meta).unwrap();
    let back = metadata(&with).unwrap();
    assert_eq!((back.icc, back.xmp), (meta.icc.clone(), meta.xmp.clone()));
    assert_eq!(decode(&with).unwrap(), image);
    let again = embed_metadata(
        &with,
        &Metadata {
            xmp: Some(b"<other/>".to_vec()),
            ..Metadata::default()
        },
    )
    .unwrap();
    let back = metadata(&again).unwrap();
    assert_eq!((back.icc, back.xmp), (meta.icc, Some(b"<other/>".to_vec())));
}

#[cfg(feature = "tiff")]
fn tiff_exif_block() -> Vec<u8> {
    let mut block = b"II*\0\x08\0\0\0".to_vec();
    block.extend_from_slice(&[2, 0]);
    block.extend_from_slice(&[0x0F, 0x01, 2, 0, 6, 0, 0, 0, 44, 0, 0, 0]);
    block.extend_from_slice(&[0x69, 0x87, 4, 0, 1, 0, 0, 0, 50, 0, 0, 0]);
    block.extend_from_slice(&[0, 0, 0, 0]);
    assert_eq!(block.len(), 38);
    block.extend_from_slice(&[0; 6]);
    block.extend_from_slice(b"Maker\0");
    block.extend_from_slice(&[1, 0]);
    block.extend_from_slice(&[0x27, 0x88, 3, 0, 1, 0, 0, 0, 100, 0, 0, 0]);
    block.extend_from_slice(&[0, 0, 0, 0]);
    assert_eq!(block.len(), 68);
    block
}

#[cfg(feature = "tiff")]
#[test]
fn exif_is_written_into_tiff_with_rebased_offsets() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let tiff = image.encode(Encode::Tiff).unwrap();
    assert_eq!(&tiff[..4], b"II*\0");
    let block = tiff_exif_block();
    let meta = Metadata {
        exif: Some(block),
        ..Metadata::default()
    };
    let with = embed_metadata(&tiff, &meta).unwrap();
    let parsed = read_exif(&with).unwrap().unwrap();
    assert_eq!(parsed.make().as_deref(), Some("Maker"));
    assert_eq!(parsed.iso(), Some(100));
    assert_eq!(decode(&with).unwrap(), image);
}

#[cfg(feature = "tiff")]
#[test]
fn embedding_exif_into_a_tiff_twice_keeps_the_pixels_and_the_last_iso() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let tiff = image.encode(Encode::Tiff).unwrap();
    let first = tiff_exif_block();
    let mut second = first.clone();
    second[60] = 200;
    let once = embed_metadata(
        &tiff,
        &Metadata {
            exif: Some(first),
            ..Metadata::default()
        },
    )
    .unwrap();
    let twice = embed_metadata(
        &once,
        &Metadata {
            exif: Some(second),
            ..Metadata::default()
        },
    )
    .unwrap();
    let parsed = read_exif(&twice).unwrap().unwrap();
    assert_eq!(parsed.iso(), Some(200));
    assert_eq!(decode(&twice).unwrap(), image);
}

#[cfg(feature = "tiff")]
#[test]
fn icc_and_xmp_keep_the_pixels_of_every_tiff_layout() {
    use imagia::TiffCompression;

    let image = Image::from_u8(
        70,
        50,
        ColorType::Rgb,
        (0..70 * 50 * 3).map(|i| (i * 13 % 247) as u8).collect(),
    )
    .unwrap();
    let meta = Metadata {
        icc: Some(vec![5; 77]),
        xmp: Some(b"<xmp/>".to_vec()),
        ..Metadata::default()
    };
    for compression in [
        TiffCompression::None,
        TiffCompression::Lzw,
        TiffCompression::PackBits,
        TiffCompression::Deflate,
    ] {
        let files = [
            image.encode(Encode::TiffWith { compression }).unwrap(),
            image.encode(Encode::TiffTiled { compression, tile: 16 }).unwrap(),
        ];
        for file in files {
            let with = embed_metadata(&file, &meta).unwrap();
            let back = metadata(&with).unwrap();
            assert_eq!(
                (back.icc, back.xmp),
                (meta.icc.clone(), meta.xmp.clone()),
                "{compression:?}"
            );
            assert_eq!(decode(&with).unwrap(), image, "{compression:?}");
        }
    }
}

#[test]
fn the_tags_of_a_tiff_are_read_with_read_exif() {
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend_from_slice(&[2, 0]);
    tiff.extend_from_slice(&[0x0F, 0x01, 2, 0, 3, 0, 0, 0, b'A', b'B', 0, 0]);
    tiff.extend_from_slice(&[0x69, 0x87, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0]);
    tiff.extend_from_slice(&[0, 0, 0, 0]);
    tiff.extend_from_slice(&[1, 0]);
    tiff.extend_from_slice(&[0x27, 0x88, 3, 0, 1, 0, 0, 0, 100, 0, 0, 0]);
    tiff.extend_from_slice(&[0, 0, 0, 0]);
    assert_eq!(tiff.len(), 56);
    let parsed = read_exif(&tiff).unwrap().unwrap();
    assert_eq!(parsed.make().as_deref(), Some("AB"));
    assert_eq!(parsed.iso(), Some(100));
}

#[cfg(feature = "tiff")]
#[test]
fn big_endian_exif_is_turned_little_endian_and_a_block_without_a_header_is_refused_for_tiff() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let tiff = image.encode(Encode::Tiff).unwrap();
    assert_eq!(&tiff[..4], b"II*\0");
    let mut big_endian = b"MM\0*\0\0\0\x08".to_vec();
    big_endian.extend_from_slice(&[0, 2]);
    big_endian.extend_from_slice(&[0x01, 0x0F, 0, 2, 0, 0, 0, 6, 0, 0, 0, 44]);
    big_endian.extend_from_slice(&[0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0, 50]);
    big_endian.extend_from_slice(&[0; 10]);
    big_endian.extend_from_slice(b"Maker\0");
    big_endian.extend_from_slice(&[0, 2]);
    big_endian.extend_from_slice(&[0x88, 0x27, 0, 3, 0, 0, 0, 1, 0x01, 0x90, 0, 0]);
    big_endian.extend_from_slice(&[0x82, 0x9A, 0, 5, 0, 0, 0, 1, 0, 0, 0, 80]);
    big_endian.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 100]);
    let meta = Metadata {
        exif: Some(big_endian),
        ..Metadata::default()
    };
    let with = embed_metadata(&tiff, &meta).unwrap();
    let parsed = read_exif(&with).unwrap().unwrap();
    assert_eq!(parsed.make().as_deref(), Some("Maker"));
    assert_eq!(parsed.iso(), Some(400));
    assert_eq!(parsed.exposure_time(), Some(0.01));
    assert_eq!(decode(&with).unwrap(), image);
    let meta = Metadata {
        exif: Some(b"not a tiff header".to_vec()),
        ..Metadata::default()
    };
    embed_metadata(&tiff, &meta).unwrap_err();
}

#[cfg(feature = "tiff")]
#[test]
fn exif_keeps_the_pixels_of_every_tiff_layout() {
    use imagia::TiffCompression;

    let image = Image::from_u8(
        70,
        50,
        ColorType::Rgb,
        (0..70 * 50 * 3).map(|i| (i * 13 % 247) as u8).collect(),
    )
    .unwrap();
    let meta = Metadata {
        exif: Some(tiff_exif_block()),
        ..Metadata::default()
    };
    for compression in [
        TiffCompression::None,
        TiffCompression::Lzw,
        TiffCompression::PackBits,
        TiffCompression::Deflate,
    ] {
        let files = [
            image.encode(Encode::TiffWith { compression }).unwrap(),
            image.encode(Encode::TiffTiled { compression, tile: 16 }).unwrap(),
        ];
        for file in files {
            let with = embed_metadata(&file, &meta).unwrap();
            let parsed = read_exif(&with).unwrap().unwrap();
            assert_eq!(parsed.iso(), Some(100));
            assert_eq!(decode(&with).unwrap(), image);
        }
    }
}

#[cfg(feature = "tiff")]
#[test]
fn icc_xmp_and_exif_together_survive_in_a_tiff() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let tiff = image.encode(Encode::Tiff).unwrap();
    let meta = Metadata {
        icc: Some(vec![7; 129]),
        xmp: Some(b"<xmp/>".to_vec()),
        exif: Some(tiff_exif_block()),
        ..Metadata::default()
    };
    let with = embed_metadata(&tiff, &meta).unwrap();
    let back = metadata(&with).unwrap();
    assert_eq!((back.icc.clone(), back.xmp), (meta.icc, meta.xmp));
    assert_eq!(read_exif(&with).unwrap().unwrap().iso(), Some(100));
    assert_eq!(decode(&with).unwrap(), image);
}

/// Fuzz find: a JPEG segment length below 2 sliced past the segment.
#[test]
fn jpeg_segment_length_below_two_is_an_error() {
    let meta = imagia::Metadata {
        xmp: Some(b"<x/>".to_vec()),
        ..imagia::Metadata::default()
    };
    imagia::embed_metadata(&[0xFF, 0xD8, 0xFF, 0xFF, 0xFF, 0xD9, 0, 0], &meta).unwrap_err();
}

#[cfg(feature = "metadata")]
#[test]
fn iptc_is_written_into_and_read_back_from_jpeg() {
    let image = Image::from_u8(16, 16, ColorType::Rgb, vec![100; 16 * 16 * 3]).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let mut iptc = imagia::meta::Iptc::default();
    iptc.set("Headline", &["Hello"]).unwrap();
    let meta = Metadata {
        iptc: Some(iptc.to_bytes()),
        ..Metadata::default()
    };
    let out = embed_metadata(&jpeg, &meta).unwrap();
    let back = metadata(&out).unwrap();
    assert_eq!(back.iptc, meta.iptc);
    let parsed = imagia::meta::read_iptc(&out).unwrap().unwrap();
    assert_eq!(parsed.get("Headline"), ["Hello"]);
    assert_eq!(decode(&out).unwrap(), decode(&jpeg).unwrap());
}

#[cfg(feature = "tiff")]
#[test]
fn encode_with_writes_exif_icc_and_xmp_into_tiff() {
    let image = Image::from_u8(9, 5, ColorType::Rgb, (0..9 * 5 * 3).map(|i| (i * 3) as u8).collect()).unwrap();
    let meta = Metadata {
        exif: Some(tiff_exif_block()),
        icc: Some(vec![9; 301]),
        xmp: Some(b"<xmp/>".to_vec()),
        ..Metadata::default()
    };
    let bytes = image
        .encode_with(
            Encode::Tiff,
            &EncodeOptions {
                metadata: Some(meta.clone()),
            },
        )
        .unwrap();
    let back = metadata(&bytes).unwrap();
    assert_eq!((back.icc, back.xmp), (meta.icc, meta.xmp));
    assert_eq!(read_exif(&bytes).unwrap().unwrap().iso(), Some(100));
    assert_eq!(decode(&bytes).unwrap(), image);
}
