//! `Decode::repair`: a damaged file comes back as a valid file of the same format.
#![cfg(all(feature = "png", feature = "metadata"))]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Error, FillMode, Format, Image, Metadata, Verdict};

const SIDE: u32 = 64;

fn picture() -> Image {
    let mut state = 1_u32;
    let data: Vec<u8> = (0..SIDE * SIDE * 3)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as u8
        })
        .collect();
    Image::from_u8(SIDE, SIDE, ColorType::Rgb, data).unwrap()
}

fn rows_of(image: &Image, rows: usize) -> Vec<u8> {
    let len = image.width() as usize * 3 * rows;
    image.as_u8().unwrap()[..len].to_vec()
}

#[test]
fn an_intact_file_comes_back_unchanged() {
    let bytes = picture().encode(Encode::Png).unwrap();
    let fixed = Decode::new(&bytes).repair(FillMode::Gray).unwrap();
    assert_eq!(fixed.verdict, Verdict::Intact);
    assert_eq!(fixed.bytes, bytes);
    assert!(fixed.encoder.is_none());
}

#[test]
fn a_cut_png_is_rewritten_as_a_strictly_valid_png() {
    let bytes = picture().encode(Encode::Png).unwrap();
    let cut = &bytes[..bytes.len() * 2 / 3];
    let fixed = Decode::new(cut).format(Format::Png).repair(FillMode::Gray).unwrap();
    assert_eq!(fixed.verdict, Verdict::Partial);
    assert!(fixed.lossless && fixed.encoder == Some(Encode::Png));
    let back = Decode::new(&fixed.bytes).strict(true).run().unwrap();
    assert_eq!((back.width(), back.height()), (SIDE, SIDE));
    let valid = fixed.extent.unwrap().valid_rows;
    assert!(valid > 0 && valid < SIDE as usize);
    assert_eq!(rows_of(&back, valid), rows_of(&picture(), valid));
    let filled = back.as_u8().unwrap()[SIDE as usize * 3 * valid..].to_vec();
    assert!(filled.iter().all(|&v| v == 128));
}

#[test]
fn tolerated_files_are_rewritten_and_keep_their_metadata() {
    let source = imagia::embed_metadata(
        &picture().encode(Encode::Png).unwrap(),
        &Metadata {
            xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
            ..Metadata::default()
        },
    )
    .unwrap();
    let mut bytes = source;
    bytes.extend_from_slice(b"trailing junk");
    let fixed = Decode::new(&bytes).repair(FillMode::Zeros).unwrap();
    assert_eq!(fixed.verdict, Verdict::Tolerated);
    Decode::new(&fixed.bytes).strict(true).run().unwrap();
    assert!(imagia::metadata(&fixed.bytes).unwrap().xmp.is_some());
}

#[test]
fn garbage_has_nothing_to_repair() {
    assert!(matches!(
        Decode::new(&[0u8; 100]).repair(FillMode::Gray),
        Err(Error::UnknownFormat)
    ));
    let bytes = picture().encode(Encode::Png).unwrap();
    Decode::new(&bytes[..20])
        .format(Format::Png)
        .repair(FillMode::Gray)
        .unwrap_err();
}

#[cfg(feature = "tiff")]
#[test]
fn a_tiff_with_damaged_tiles_is_rewritten_as_a_tiff() {
    let bytes = picture()
        .encode(Encode::TiffTiled {
            compression: imagia::TiffCompression::Deflate,
            tile: 16,
        })
        .unwrap();
    let mut damaged = bytes.clone();
    for byte in &mut damaged[bytes.len() * 3 / 5..bytes.len() * 4 / 5] {
        *byte = 0xFF;
    }
    let fixed = Decode::new(&damaged).repair(FillMode::Gray).unwrap();
    assert_eq!(fixed.verdict, Verdict::Partial);
    assert_eq!(Format::detect(&fixed.bytes), Some(Format::Tiff));
    Decode::new(&fixed.bytes).strict(true).run().unwrap();
}

#[cfg(feature = "jpeg")]
#[test]
fn a_cut_jpeg_is_rewritten_lossy_with_other_fill_modes() {
    let bytes = picture().encode(Encode::JPEG_DEFAULT).unwrap();
    let fixed = Decode::new(&bytes[..bytes.len() * 3 / 4])
        .repair(FillMode::Zeros)
        .unwrap();
    assert!(!fixed.lossless);
    assert!(fixed.encoder.is_some());
    assert_eq!(Format::detect(&fixed.bytes), Some(Format::Jpeg));
    Decode::new(&fixed.bytes).strict(true).run().unwrap();
}

#[cfg(feature = "jpeg")]
#[test]
fn a_cut_jpeg_keeps_its_coefficients_with_the_gray_fill() {
    let bytes = picture().encode(Encode::JPEG_DEFAULT).unwrap();
    let cut = &bytes[..bytes.len() * 3 / 4];
    let fixed = Decode::new(cut).repair(FillMode::Gray).unwrap();
    assert!(fixed.lossless);
    assert!(fixed.encoder.is_none());
    let recovered = Decode::new(cut).partial(true).run().unwrap();
    let again = Decode::new(&fixed.bytes).strict(true).run().unwrap();
    assert_eq!(again.as_u8(), recovered.as_u8());
}
