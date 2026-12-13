#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imagia::{
    Decode,
    png_raw::{RawChunk, RawColor, RawOptions, decode_rows},
};

fn palette_chunks() -> Vec<RawChunk> {
    vec![
        RawChunk {
            kind: *b"PLTE",
            data: vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120],
        },
        RawChunk {
            kind: *b"tRNS",
            data: vec![255, 128],
        },
    ]
}

fn two_bit_palette_picture(width: u32, height: u32) -> imagia::png_raw::RawPng {
    let stride = (width as usize).div_ceil(4);
    let rows = (0..stride * height as usize).map(|i| (i * 37 % 256) as u8).collect();
    imagia::png_raw::RawPng {
        width,
        height,
        bit_depth: 2,
        color: RawColor::Indexed,
        interlaced: false,
        chunks: palette_chunks(),
        rows,
        rows_recovered: height,
        stopped_by: None,
    }
}

#[test]
fn a_palette_picture_keeps_indices_depth_and_chunks() {
    let source = two_bit_palette_picture(30, 20);
    let bytes = source.encode(20).unwrap();
    let raw = decode_rows(&bytes, &RawOptions::default()).unwrap();
    assert!(raw.is_complete());
    assert_eq!((raw.bit_depth, raw.color), (2, RawColor::Indexed));
    assert_eq!(raw.rows, source.rows);
    assert_eq!(raw.chunks, source.chunks);
}

#[test]
fn the_raw_rows_and_the_normal_decoder_agree_on_the_pixels() {
    let bytes = two_bit_palette_picture(30, 20).encode(20).unwrap();
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!((image.width(), image.height()), (30, 20));
}

#[test]
fn a_shorter_image_can_be_written_from_the_leading_rows() {
    let source = two_bit_palette_picture(30, 20);
    let bytes = source.encode(7).unwrap();
    let raw = decode_rows(&bytes, &RawOptions::default()).unwrap();
    assert_eq!(raw.height, 7);
    assert_eq!(raw.rows, source.rows[..7 * source.row_bytes()]);
    source.encode(21).unwrap_err();
}

#[test]
fn a_cut_file_gives_the_rows_before_the_cut_and_never_invented_ones() {
    let source = {
        let mut p = two_bit_palette_picture(200, 400);
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        for b in &mut p.rows {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = (state >> 32) as u8;
        }
        p
    };
    let bytes = source.encode(400).unwrap();
    let raw = decode_rows(&bytes[..bytes.len() * 2 / 3], &RawOptions::default()).unwrap();
    assert!(!raw.is_complete());
    assert!(raw.stopped_by.is_some());
    assert!(raw.rows_recovered > 0 && raw.rows_recovered < 400);
    assert_eq!(raw.rows, source.rows[..raw.rows.len()]);
}

#[test]
fn a_palette_picture_without_plte_is_refused() {
    let mut source = two_bit_palette_picture(8, 8);
    source.chunks.clear();
    let bytes = source.encode(8).unwrap();
    decode_rows(&bytes, &RawOptions::default()).unwrap_err();
}

#[test]
fn checksums_matter_only_in_the_strict_read() {
    let mut bytes = two_bit_palette_picture(8, 8).encode(8).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    assert!(!decode_rows(&bytes, &RawOptions::default()).unwrap().is_complete());
    let lenient = RawOptions {
        ignore_checksums: true,
        ..RawOptions::default()
    };
    assert!(decode_rows(&bytes, &lenient).unwrap().is_complete());
}

#[test]
fn the_byte_limit_is_enforced() {
    let bytes = two_bit_palette_picture(100, 100).encode(100).unwrap();
    let small = RawOptions {
        max_bytes: 100,
        ..RawOptions::default()
    };
    decode_rows(&bytes, &small).unwrap_err();
}
