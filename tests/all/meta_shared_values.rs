//! EXIF blocks and TIFF files whose entries share values, overlap or point nowhere: removing one entry must not damage
//! what others still use.
#![cfg(all(feature = "metadata", feature = "tiff"))]

use imagia::{
    ColorType, Encode, Image, Metadata, MetadataKinds, decode, embed_metadata,
    meta::{Exif, Ifd, Tag, Value},
    read_exif, strip_metadata,
};

const ASCII: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;
const IFD_POINTER: u16 = 13;
const X_RESOLUTION: u16 = 0x011A;
const Y_RESOLUTION: u16 = 0x011B;
const EXIF_IFD: u16 = 0x8769;

type Row = (u16, u16, u32, u32);

fn directory(rows: &[Row], next: u32) -> Vec<u8> {
    let mut out = (rows.len() as u16).to_le_bytes().to_vec();
    for &(tag, kind, count, value) in rows {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&next.to_le_bytes());
    out
}

const fn directory_len(rows: usize) -> u32 {
    2 + 12 * rows as u32 + 4
}

/// A little-endian block: the first directory at 8, then `rest`.
fn block(rows: &[Row], next: u32, rest: &[u8]) -> Vec<u8> {
    [b"II*\0\x08\0\0\0", &directory(rows, next)[..], rest].concat()
}

fn rational(n: u32, d: u32) -> Vec<u8> {
    [n.to_le_bytes(), d.to_le_bytes()].concat()
}

fn primary(id: u16) -> Tag {
    Tag { ifd: Ifd::Primary, id }
}

/// Both resolutions point at the same rational, as several writers do for equal values.
fn shared_resolution() -> Vec<u8> {
    let at = 8 + directory_len(2);
    let rows = [(X_RESOLUTION, RATIONAL, 1, at), (Y_RESOLUTION, RATIONAL, 1, at)];
    block(&rows, 0, &rational(300, 1))
}

#[test]
fn a_value_used_by_two_tags_survives_the_removal_of_one() {
    let mut exif = Exif::parse(&shared_resolution()).unwrap();
    assert!(exif.remove("XResolution").unwrap());
    assert_eq!(exif.get("YResolution"), Some(Value::Rational(vec![(300, 1)])));
    assert!(exif.remove("YResolution").unwrap());
    assert!(!exif.as_bytes().windows(4).any(|w| w == 300_u32.to_le_bytes()));
}

#[test]
fn a_value_used_by_two_tags_survives_a_change_of_one() {
    let mut exif = Exif::parse(&shared_resolution()).unwrap();
    exif.set("XResolution", (72, 1)).unwrap();
    assert_eq!(exif.get("XResolution"), Some(Value::Rational(vec![(72, 1)])));
    assert_eq!(exif.get("YResolution"), Some(Value::Rational(vec![(300, 1)])));
}

#[test]
fn a_value_shared_with_the_thumbnail_directory_survives_without_it() {
    let thumb_at = 8 + directory_len(1);
    let value_at = thumb_at + directory_len(1);
    let mut rest = directory(&[(X_RESOLUTION, RATIONAL, 1, value_at)], 0);
    rest.extend(rational(300, 1));
    let mut exif = Exif::parse(&block(&[(X_RESOLUTION, RATIONAL, 1, value_at)], thumb_at, &rest)).unwrap();
    assert!(exif.remove_thumbnail());
    assert_eq!(exif.get("XResolution"), Some(Value::Rational(vec![(300, 1)])));
}

#[test]
fn an_empty_thumbnail_at_the_end_of_the_block_is_removed() {
    let thumb_at = 8 + directory_len(1);
    let end = thumb_at + directory_len(2);
    let thumb = directory(&[(0x0201, LONG, 1, end), (0x0202, LONG, 1, 0)], 0);
    let mut exif = Exif::parse(&block(&[(0x0112, SHORT, 1, 6)], thumb_at, &thumb)).unwrap();
    assert!(exif.remove_thumbnail());
    assert_eq!(exif.orientation(), Some(6));
    assert_eq!(exif.as_bytes().len(), thumb_at as usize);
}

#[test]
fn ascii_values_end_at_the_padding() {
    let at = 8 + directory_len(1);
    let exif = Exif::parse(&block(&[(0x010F, ASCII, 8, at)], 0, b"Canon\0\0\0")).unwrap();
    assert_eq!(exif.make().as_deref(), Some("Canon"));
}

#[test]
fn unicode_user_comments_are_read_in_both_byte_orders() {
    let units: Vec<u16> = "Zażółć 1".encode_utf16().collect();
    let with = |mark: &[u8], order: fn(u16) -> [u8; 2]| {
        let mut raw = b"UNICODE\0".to_vec();
        raw.extend_from_slice(mark);
        raw.extend(units.iter().flat_map(|&u| order(u)));
        Value::Undefined(raw).as_user_comment()
    };
    for (mark, order) in [
        (&b""[..], u16::to_be_bytes as fn(u16) -> [u8; 2]),
        (b"", u16::to_le_bytes),
        (b"\xFE\xFF", u16::to_be_bytes),
        (b"\xFF\xFE", u16::to_le_bytes),
    ] {
        assert_eq!(with(mark, order).as_deref(), Some("Zażółć 1"));
    }
}

fn picture() -> Image {
    let data = (0..20 * 10 * 3).map(|i| (i * 7 % 256) as u8).collect();
    Image::from_u8(20, 10, ColorType::Rgb, data).unwrap()
}

/// The TIFF with `rows` added to its first directory, which moves to the end followed by `rest`.
fn tiff_with(rows: impl Fn(u32) -> Vec<Row>, next: u32, rest: &[u8]) -> Vec<u8> {
    let mut file = picture().encode(Encode::Tiff).unwrap();
    assert_eq!(&file[..4], b"II*\0");
    let at = u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize;
    let count = usize::from(u16::from_le_bytes([file[at], file[at + 1]]));
    let mut all: Vec<Row> = (0..count)
        .map(|i| {
            let row = &file[at + 2 + 12 * i..];
            (
                u16::from_le_bytes([row[0], row[1]]),
                u16::from_le_bytes([row[2], row[3]]),
                u32::from_le_bytes(row[4..8].try_into().unwrap()),
                u32::from_le_bytes(row[8..12].try_into().unwrap()),
            )
        })
        .collect();
    file.resize(file.len().next_multiple_of(2), 0);
    let new_at = file.len() as u32;
    let rest_at = new_at + directory_len(count + rows(0).len());
    all.extend(rows(rest_at));
    all.sort_by_key(|r| r.0);
    file.extend(directory(&all, next));
    file.extend_from_slice(rest);
    file[4..8].copy_from_slice(&new_at.to_le_bytes());
    file
}

#[test]
fn stripping_a_tiff_keeps_a_value_that_another_tag_shares() {
    const IMAGE_DESCRIPTION: u16 = 0x010E;
    const ARTIST: u16 = 0x013B;
    let text = b"the same words\0";
    let len = text.len() as u32;
    let file = tiff_with(
        |at| vec![(IMAGE_DESCRIPTION, ASCII, len, at), (ARTIST, ASCII, len, at)],
        0,
        text,
    );
    let stripped = strip_metadata(&file, MetadataKinds::EXIF).unwrap();
    let exif = read_exif(&stripped).unwrap().unwrap();
    assert_eq!(exif.get("Artist"), None);
    assert_eq!(
        exif.get("ImageDescription"),
        Some(Value::Ascii("the same words".into()))
    );
    let clean = strip_metadata(&stripped, MetadataKinds::COMMENTS).unwrap();
    assert!(!clean.windows(4).any(|w| w == b"same"));
    assert_eq!(decode(&clean).unwrap(), picture());
}

#[test]
fn a_tiff_with_a_null_exif_pointer_keeps_its_header_when_stripped() {
    // read as a directory, the header asks for 0x4949 entries, so the file has to be larger than that
    let padding = vec![7; 0x4949 * 12 + 64];
    let file = tiff_with(|_| vec![(EXIF_IFD, LONG, 1, 0)], 0, &padding);
    let stripped = strip_metadata(&file, MetadataKinds::EXIF).unwrap();
    assert_eq!(decode(&stripped).unwrap(), picture());
    let edited = imagia::edit_exif(&file, |e| e.remove("ExifIFD").map(drop)).unwrap();
    assert_eq!(decode(&edited).unwrap(), picture());
}

#[test]
fn the_second_page_of_a_tiff_is_not_a_thumbnail() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/corpus/tiff/src00-61x37-multipage.tif"
    );
    let file = std::fs::read(path).unwrap();
    let pages = |file: &[u8]| imagia::Decode::new(file).frames().unwrap();
    assert!(pages(&file).len() > 1);
    let edited = imagia::edit_exif(&file, |e| {
        assert!(!e.remove_thumbnail());
        e.set("Artist", "somebody with a name")
    })
    .unwrap();
    assert_eq!(pages(&edited), pages(&file));
}

#[test]
fn tags_that_describe_another_picture_do_not_get_into_a_tiff() {
    let icc = b"profile of the block".to_vec();
    let rows = [
        (0x0100, LONG, 1, 4000),
        (0x0101, LONG, 1, 3000),
        (0x0103, SHORT, 1, 7),
        (0x010F, ASCII, 4, u32::from_le_bytes(*b"Cam\0")),
        (0x013D, SHORT, 1, 2),
        (0x8773, 7, 4, 0x0101_0101),
    ];
    let meta = Metadata {
        exif: Some(block(&rows, 0, &[])),
        icc: Some(icc.clone()),
        ..Metadata::default()
    };
    let out = embed_metadata(&picture().encode(Encode::Tiff).unwrap(), &meta).unwrap();
    assert_eq!(decode(&out).unwrap(), picture());
    let exif = read_exif(&out).unwrap().unwrap();
    assert_eq!(exif.make().as_deref(), Some("Cam"));
    assert_eq!(exif.entries().iter().filter(|e| e.tag == primary(0x8773)).count(), 1);
    assert_eq!(imagia::metadata(&out).unwrap().icc, Some(icc));
}

/// The block in the other byte order; `RATIONAL`, `LONG` and `IFD_POINTER` data after the directories is 32-bit.
fn big_endian(little: &[u8], directories: &[usize]) -> Vec<u8> {
    let mut out = b"MM\0*\0\0\0\x08".to_vec();
    let mut at = 8;
    for &rows in directories {
        out.extend(little[at..at + 2].iter().rev());
        at += 2;
        for _ in 0..rows {
            for size in [2, 2, 4, 4] {
                out.extend(little[at..at + size].iter().rev());
                at += size;
            }
        }
        out.extend(little[at..at + 4].iter().rev());
        at += 4;
    }
    for word in little[at..].chunks(4) {
        out.extend(word.iter().rev());
    }
    out
}

#[test]
fn embedded_exif_keeps_shared_values_and_ifd_typed_pointers() {
    let exif_at = 8 + directory_len(3);
    let value_at = exif_at + directory_len(1);
    let mut rest = directory(&[(0x829A, RATIONAL, 1, value_at)], 0);
    rest.extend(rational(300, 1));
    let rows = [
        (X_RESOLUTION, RATIONAL, 1, value_at),
        (Y_RESOLUTION, RATIONAL, 1, value_at),
        (EXIF_IFD, IFD_POINTER, 1, exif_at),
    ];
    let little = block(&rows, 0, &rest);
    for exif in [big_endian(&little, &[3, 1]), little] {
        let meta = Metadata {
            exif: Some(exif),
            ..Metadata::default()
        };
        let out = embed_metadata(&picture().encode(Encode::Tiff).unwrap(), &meta).unwrap();
        let read = read_exif(&out).unwrap().unwrap();
        let expected = Some(Value::Rational(vec![(300, 1)]));
        assert_eq!(read.get("XResolution"), expected);
        assert_eq!(read.get("YResolution"), expected);
        assert_eq!(read.exposure_time(), Some(300.0));
    }
}
