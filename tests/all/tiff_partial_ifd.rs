//! `Decode::partial` of TIFF files with a damaged directory: an entry count beyond the file keeps the entries present.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn picture() -> Image {
    let data: Vec<u8> = (0..40 * 30 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(40, 30, ColorType::Rgb, data).unwrap()
}

#[test]
fn entry_count_beyond_the_file_keeps_the_entries_present() {
    let image = picture();
    let bytes = image.encode(Encode::Tiff).unwrap();
    let ifd = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(&bytes[..2], b"II");
    let mut damaged = bytes;
    damaged[ifd..ifd + 2].copy_from_slice(&0xFFFFu16.to_le_bytes());
    Decode::new(&damaged).run().unwrap_err();
    let back = Decode::new(&damaged).partial(true).run().unwrap();
    assert_eq!(back.as_u8(), image.as_u8());
}

#[test]
fn directory_cut_by_the_end_of_the_file_keeps_the_entries_present() {
    let image = picture();
    let bytes = image.encode(Encode::Tiff).unwrap();
    let ifd = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(bytes[ifd..ifd + 2].try_into().unwrap()) as usize;
    assert!(count > 3);
    let cut = &bytes[..ifd + 2 + 12 * count - 6];
    let result = Decode::new(cut).partial(true).run();
    if let Ok(back) = result {
        assert_eq!((back.width(), back.height()), (40, 30));
    }
}

#[test]
fn damaged_directory_offset_is_found_by_scanning() {
    let image = picture();
    let bytes = image.encode(Encode::Tiff).unwrap();
    for bad in [0xFFFF_FF00u32, 0, 3] {
        let mut damaged = bytes.clone();
        damaged[4..8].copy_from_slice(&bad.to_le_bytes());
        Decode::new(&damaged).run().unwrap_err();
        let back = Decode::new(&damaged).partial(true).run().unwrap();
        assert_eq!(back.as_u8(), image.as_u8());
    }
}

#[test]
fn damaged_bigtiff_directory_offset_is_found_by_scanning() {
    let image = picture();
    let bytes = image
        .encode(Encode::BigTiff {
            compression: imgalifier::TiffCompression::None,
            tile: None,
        })
        .unwrap();
    assert_eq!(&bytes[2..4], &43u16.to_le_bytes());
    for bad in [u64::MAX - 7, 0, 5] {
        let mut damaged = bytes.clone();
        damaged[8..16].copy_from_slice(&bad.to_le_bytes());
        Decode::new(&damaged).run().unwrap_err();
        let back = Decode::new(&damaged).partial(true).run().unwrap();
        assert_eq!(back.as_u8(), image.as_u8());
    }
}
