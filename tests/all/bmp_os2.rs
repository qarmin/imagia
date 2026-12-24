//! Bitmap layouts of OS/2 2.x and Windows CE that our encoder does not write, assembled by hand.
#![cfg(feature = "bmp")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, ErrorKind, Image, decode, info};

const NONE: u32 = 0;
const HUFFMAN_1D: u32 = 3;
const RLE24: u32 = 4;

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const DARK: [u8; 3] = [10, 20, 30];

fn bmp(header: u32, (w, h): (u32, u32), bpp: u16, compression: u32, palette: &[[u8; 3]], pixels: &[u8]) -> Vec<u8> {
    let mut dib = header.to_le_bytes().to_vec();
    dib.extend(w.to_le_bytes());
    dib.extend(h.to_le_bytes());
    dib.extend(1u16.to_le_bytes());
    dib.extend(bpp.to_le_bytes());
    dib.extend(compression.to_le_bytes());
    dib.resize(header as usize, 0);
    for [r, g, b] in palette {
        dib.extend([*b, *g, *r, 0]);
    }
    let data = 14 + dib.len() as u32;
    let mut file = b"BM".to_vec();
    file.extend((data + pixels.len() as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend(data.to_le_bytes());
    file.extend(dib);
    file.extend(pixels);
    file
}

fn rgb(w: u32, h: u32, pixels: &[[u8; 3]]) -> Image {
    Image::from_u8(w, h, ColorType::Rgb, pixels.concat()).unwrap()
}

/// 3x2, bottom row first: a run of two reds and one literal-free blue run, then three literal pixels with a pad byte.
fn rle24_pixels() -> Vec<u8> {
    let mut data = vec![2, 0, 0, 255, 1, 255, 0, 0, 0, 0];
    data.extend([0, 3, 0, 255, 0, 30, 20, 10, 0, 0, 255, 0]);
    data.extend([0, 0, 0, 1]);
    data
}

#[test]
fn rle24_runs_and_literals() {
    let file = bmp(64, (3, 2), 24, RLE24, &[], &rle24_pixels());
    let expected = rgb(3, 2, &[GREEN, DARK, RED, RED, RED, BLUE]);
    assert_eq!(decode(&file).unwrap(), expected);
    assert_eq!(Decode::new(&file).strict(true).run().unwrap(), expected);
    let header = info(&file).unwrap();
    assert_eq!(
        (header.width, header.height, header.channels, header.bits),
        (3, 2, 3, 8)
    );
}

#[test]
fn cut_rle24_is_truncated_and_partial_keeps_the_rows_read() {
    let file = bmp(64, (3, 2), 24, RLE24, &[], &rle24_pixels());
    let cut = &file[..14 + 64 + 14];
    assert_eq!(decode(cut).unwrap_err().kind(), ErrorKind::Truncated);
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!(&image.as_u8().unwrap()[9..], [RED, RED, BLUE].concat());
}

#[test]
fn sixteen_byte_header_of_os2() {
    let file = bmp(16, (3, 1), 4, NONE, &[RED, GREEN, BLUE], &[0x20, 0x10, 0, 0]);
    // the header ends before the compression field
    assert_eq!(file.len(), 14 + 16 + 12 + 4);
    assert_eq!(decode(&file).unwrap(), rgb(3, 1, &[BLUE, RED, GREEN]));
}

#[test]
fn two_bits_per_pixel() {
    let palette = [RED, GREEN, BLUE, DARK];
    let file = bmp(40, (5, 1), 2, NONE, &palette, &[0b11_10_01_00, 0b01_00_00_00, 0, 0]);
    assert_eq!(decode(&file).unwrap(), rgb(5, 1, &[DARK, BLUE, GREEN, RED, GREEN]));
}

#[test]
fn os2_huffman_is_refused_instead_of_read_as_plain_pixels() {
    let file = bmp(64, (8, 1), 1, HUFFMAN_1D, &[RED, GREEN], &[0x5A, 0, 0, 0]);
    assert_eq!(decode(&file).unwrap_err().kind(), ErrorKind::Unsupported);
}
