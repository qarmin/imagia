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

fn turned(file: &[u8], orientation: u16) -> Vec<u8> {
    let mut exif = imagia::meta::Exif::empty();
    exif.set(imagia::meta::Tag::ORIENTATION, orientation).unwrap();
    let metadata = Metadata {
        exif: Some(exif.into_bytes()),
        ..Metadata::default()
    };
    imagia::embed_metadata(file, &metadata).unwrap()
}

#[test]
fn a_turned_picture_is_repaired_as_it_is_stored() {
    let file = turned(&picture().encode(Encode::Png).unwrap(), 6);
    let cut = &file[..file.len() * 2 / 3];
    let stored = Decode::new(cut).repair(FillMode::Gray).unwrap();
    let asked_upright = Decode::new(cut).orient(true).repair(FillMode::Gray).unwrap();
    assert_eq!(asked_upright.bytes, stored.bytes);
    assert_eq!(
        imagia::metadata(&stored.bytes).unwrap().orientation,
        Some(imagia::ops::Orientation::Rotate90)
    );

    let report = Decode::new(cut).run_report();
    assert_eq!(report.extent, stored.extent);
    assert!(report.extent.is_some());
    // the rows of the file are columns of the upright picture
    assert_eq!(Decode::new(cut).orient(true).run_report().extent, None);
}

#[test]
fn the_extent_belongs_to_the_picture_that_was_found() {
    const SMALL: u32 = 16;
    let noise = picture().as_u8().unwrap()[..(SMALL * SMALL * 3) as usize].to_vec();
    let small = Image::from_u8(SMALL, SMALL, ColorType::Rgb, noise).unwrap();
    let (large, small) = (
        picture().encode(Encode::Png).unwrap(),
        small.encode(Encode::Png).unwrap(),
    );
    let (large, small) = (&large[..large.len() / 2], &small[..small.len() * 2 / 3]);
    let extent = |file: &[u8]| Decode::new(file).run_report().extent.unwrap();
    assert_eq!(extent(small).total_rows, SMALL as usize);
    let readable = extent(large).valid_rows;
    assert!(readable > SMALL as usize);
    for pictures in [[large, small], [small, large]] {
        let file = [&[0u8; 100], pictures[0], pictures[1]].concat();
        let report = Decode::new(&file).run_report();
        assert_eq!(report.verdict, Verdict::Partial);
        let image = report.image.unwrap();
        assert_eq!(image.height(), SIDE);
        assert_eq!(rows_of(&image, readable), rows_of(&picture(), readable));
        // The bytes behind the cut can pass for a few more rows.
        let found = report.extent.unwrap();
        assert_eq!(found.total_rows, SIDE as usize);
        assert!(found.valid_rows >= readable);
    }
}

#[test]
fn a_turned_picture_behind_unknown_bytes_has_no_extent() {
    let file = turned(&picture().encode(Encode::Png).unwrap(), 6);
    let moved = [&[0u8; 100], &file[..file.len() * 2 / 3]].concat();
    assert!(Decode::new(&moved).run_report().extent.is_some());
    assert_eq!(Decode::new(&moved).orient(true).run_report().extent, None);
}

#[cfg(feature = "jpeg")]
#[test]
fn a_cmyk_profile_does_not_stay_with_an_rgb_picture() {
    let mut icc = vec![0u8; 132];
    icc[..4].copy_from_slice(&132_u32.to_be_bytes());
    icc[16..20].copy_from_slice(b"CMYK");
    icc[36..40].copy_from_slice(b"acsp");
    let inks: Vec<u8> = (0..SIDE * SIDE * 4).map(|i| (i * 7 % 251) as u8).collect();
    let file = Image::from_u8(SIDE, SIDE, ColorType::Cmyk, inks)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    let metadata = Metadata {
        icc: Some(icc.clone()),
        ..Metadata::default()
    };
    let file = imagia::embed_metadata(&file, &metadata).unwrap();
    let cut = &file[..file.len() * 3 / 4];
    let as_rgb = Decode::new(cut).repair(FillMode::Zeros).unwrap();
    assert_eq!(imagia::info(&as_rgb.bytes).unwrap().channels, 3);
    assert_eq!(imagia::metadata(&as_rgb.bytes).unwrap().icc, None);
    let as_inks = Decode::new(cut).repair(FillMode::Gray).unwrap();
    assert!(as_inks.encoder.is_none());
    assert_eq!(imagia::metadata(&as_inks.bytes).unwrap().icc, Some(icc));
}

#[cfg(feature = "jpeg")]
#[test]
fn a_twelve_bit_jpeg_is_repaired_with_every_fill() {
    let samples = (0..SIDE * SIDE).map(|i| (i * 13 % 4096) as u16).collect();
    let file = Image::from_u16(SIDE, SIDE, 12, ColorType::Gray, samples)
        .unwrap()
        .encode(Encode::Jpeg12 {
            quality: 90,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    assert_eq!(imagia::info(&file).unwrap().bits, 12);
    let fixed = Decode::new(&file[..file.len() * 3 / 4])
        .repair(FillMode::Zeros)
        .unwrap();
    assert_eq!(fixed.verdict, Verdict::Partial);
    let back = Decode::new(&fixed.bytes).strict(true).run().unwrap();
    assert_eq!((back.width(), back.height(), back.bits()), (SIDE, SIDE, 12));
    assert_eq!(Format::detect(&fixed.bytes), Some(Format::Jpeg));
}

#[cfg(feature = "jxl")]
#[test]
fn a_repaired_jpeg_xl_is_not_turned_twice() {
    let side = 600;
    let samples = (0..side * side)
        .map(|i| ((i % side * 7) ^ (i / side * 3)) as u8)
        .collect();
    let file = Image::from_u8(side, side, ColorType::Gray, samples)
        .unwrap()
        .encode(Encode::Jxl)
        .unwrap();
    let file = turned(&file, 6);
    let fixed = Decode::new(&file[..file.len() * 4 / 5]).repair(FillMode::Gray).unwrap();
    assert_eq!(fixed.verdict, Verdict::Partial);
    let orientation = imagia::metadata(&fixed.bytes).unwrap().orientation;
    assert!(matches!(orientation, None | Some(imagia::ops::Orientation::Normal)));
}
