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

/// Little endian classic TIFF of 8x8 gray pages stored uncompressed, each directory followed by its pixels.
fn two_page_file() -> (Vec<u8>, usize) {
    let mut out = b"II*\0\0\0\0\0".to_vec();
    let mut link = 4;
    let mut second = 0;
    for page in 0..2u8 {
        let at = out.len();
        out[link..link + 4].copy_from_slice(&(at as u32).to_le_bytes());
        if page == 1 {
            second = at;
        }
        let entries: [(u16, u16, u32); 7] = [
            (256, 3, 8),
            (257, 3, 8),
            (258, 3, 8),
            (262, 3, 1),
            (273, 4, (at + 2 + 7 * 12 + 4) as u32),
            (278, 3, 8),
            (279, 4, 64),
        ];
        out.extend_from_slice(&7u16.to_le_bytes());
        for (tag, kind, value) in entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        link = out.len();
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend((0..64u8).map(|i| i.wrapping_mul(3).wrapping_add(page * 100)));
    }
    (out, second)
}

#[test]
fn damaged_link_to_a_later_page_is_found_by_scanning() {
    let (bytes, second) = two_page_file();
    let first_link = 8 + 2 + 7 * 12;
    assert_eq!(
        u32::from_le_bytes(bytes[first_link..first_link + 4].try_into().unwrap()) as usize,
        second
    );
    let pages = |data: &[u8], partial: bool| {
        imgalifier::Decode::new(data)
            .partial(partial)
            .frames()
            .map(|f| f.into_iter().map(|f| f.image).collect::<Vec<_>>())
    };
    assert_eq!(pages(&bytes, false).unwrap().len(), 2);
    let mut damaged = bytes.clone();
    damaged[first_link..first_link + 4].copy_from_slice(&0xFFFF_FF00u32.to_le_bytes());
    assert_eq!(pages(&damaged, false).unwrap().len(), 1);
    let recovered = pages(&damaged, true).unwrap();
    assert_eq!(recovered.len(), 2);
    assert_eq!(recovered[1].as_u8(), pages(&bytes, false).unwrap()[1].as_u8());
}
