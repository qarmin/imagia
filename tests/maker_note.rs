//! MakerNote decoding on hand-built EXIF blocks.
#![allow(clippy::unwrap_used)]

use imgalifier::{ExifValue, MakerNote};

fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
    let mut e = tag.to_le_bytes().to_vec();
    e.extend_from_slice(&kind.to_le_bytes());
    e.extend_from_slice(&count.to_le_bytes());
    e.extend_from_slice(&value.to_le_bytes());
    e
}

/// Little-endian TIFF with Make, an Exif IFD and `note` as its MakerNote.
fn exif_with(make: &[u8], note: &[u8]) -> Vec<u8> {
    let make_at = 8 + 2 + 2 * 12 + 4;
    let exif_at = make_at + make.len();
    let note_at = exif_at + 2 + 12 + 4;
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&entry(0x010F, 2, make.len() as u32, make_at as u32));
    out.extend_from_slice(&entry(0x8769, 4, 1, exif_at as u32));
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(make);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&entry(0x927C, 7, note.len() as u32, note_at as u32));
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(note);
    out
}

fn ifd(first: &[(u16, u16, u32, u32)], out: &mut Vec<u8>) {
    out.extend_from_slice(&(first.len() as u16).to_le_bytes());
    for &(tag, kind, count, value) in first {
        out.extend_from_slice(&entry(tag, kind, count, value));
    }
    out.extend_from_slice(&[0; 4]);
}

#[test]
fn plain_ifd_of_canon() {
    let mut note = Vec::new();
    ifd(&[(1, 3, 1, 0x1234)], &mut note);
    let note = MakerNote::parse(&exif_with(b"Canon\0", &note)).unwrap();
    assert_eq!(note.vendor, "Canon");
    assert_eq!(note.entries, [(1, ExifValue::Short(vec![0x1234]))]);
}

#[test]
fn sony_prefix_is_skipped() {
    let mut note = b"SONY DSC \0\0\0".to_vec();
    ifd(&[(2, 3, 1, 7)], &mut note);
    let note = MakerNote::parse(&exif_with(b"SONY\0", &note)).unwrap();
    assert_eq!(note.vendor, "Sony");
    assert_eq!(note.entries, [(2, ExifValue::Short(vec![7]))]);
}

#[test]
fn nikon_has_its_own_tiff_header() {
    let mut note = b"Nikon\0\x02\x10\0\0".to_vec();
    note.extend_from_slice(b"II*\0");
    note.extend_from_slice(&8u32.to_le_bytes());
    ifd(&[(3, 3, 1, 9)], &mut note);
    let note = MakerNote::parse(&exif_with(b"NIKON\0", &note)).unwrap();
    assert_eq!(note.vendor, "Nikon");
    assert_eq!(note.entries, [(3, ExifValue::Short(vec![9]))]);
}

#[test]
fn fujifilm_offsets_are_relative_to_the_note() {
    let mut note = b"FUJIFILM".to_vec();
    note.extend_from_slice(&12u32.to_le_bytes());
    ifd(&[(4, 3, 1, 5)], &mut note);
    let note = MakerNote::parse(&exif_with(b"FUJIFILM\0", &note)).unwrap();
    assert_eq!(note.vendor, "Fujifilm");
    assert_eq!(note.entries, [(4, ExifValue::Short(vec![5]))]);
}

#[test]
fn missing_or_garbage_notes_give_none() {
    assert!(MakerNote::parse(b"garbage").is_none());
    assert!(MakerNote::parse(&exif_with(b"X\0", &[0xFF; 3])).is_none());
}

#[test]
fn pentax_aoc_header_with_byte_order() {
    let mut note = b"AOC\0II".to_vec();
    ifd(&[(5, 3, 1, 11)], &mut note);
    let note = MakerNote::parse(&exif_with(b"PENTAX\0", &note)).unwrap();
    assert_eq!(note.vendor, "Pentax");
    assert_eq!(note.entries, [(5, ExifValue::Short(vec![11]))]);
}

#[test]
fn leica_header_is_skipped() {
    let mut note = b"LEICA\0\0\0".to_vec();
    ifd(&[(6, 3, 1, 12)], &mut note);
    let note = MakerNote::parse(&exif_with(b"LEICA\0", &note)).unwrap();
    assert_eq!(note.vendor, "Leica");
    assert_eq!(note.entries, [(6, ExifValue::Short(vec![12]))]);
}

#[test]
fn samsung_and_old_pentax_are_plain_ifds_named_after_the_make() {
    for (make, vendor) in [
        (&b"SAMSUNG\0"[..], "Samsung"),
        (b"PENTAX Corporation\0", "Pentax"),
        (b"RICOH IMAGING\0", "Ricoh"),
    ] {
        let mut note = Vec::new();
        ifd(&[(7, 3, 1, 13)], &mut note);
        let note = MakerNote::parse(&exif_with(make, &note)).unwrap();
        assert_eq!(note.vendor, vendor);
        assert_eq!(note.entries, [(7, ExifValue::Short(vec![13]))]);
    }
}
