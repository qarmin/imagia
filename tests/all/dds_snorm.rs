//! Signed BC4 and BC5 (FourCC `BC4S`/`BC5S`, DX10 formats 81 and 84) map -1..1 to the 8-bit range with -127 as 0.
#![cfg(feature = "dds")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode};

const SNORM_BLOCK: [u8; 8] = [0x81, 0x7F, 0x88, 0x0F, 0, 0, 0, 0];

fn dds(four_cc: [u8; 4], blocks: &[u8]) -> Vec<u8> {
    let mut out = b"DDS ".to_vec();
    let mut header = [0u8; 124];
    let put = |header: &mut [u8; 124], at: usize, v: u32| header[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut header, 0, 124);
    put(&mut header, 8, 4);
    put(&mut header, 12, 4);
    put(&mut header, 72, 32);
    put(&mut header, 76, 4);
    header[80..84].copy_from_slice(&four_cc);
    out.extend_from_slice(&header);
    out.extend_from_slice(blocks);
    out
}

#[test]
fn bc4_signed_maps_snorm_to_full_range() {
    let image = Decode::new(&dds(*b"BC4S", &SNORM_BLOCK)).run().unwrap();
    assert_eq!(image.color(), ColorType::Gray);
    let samples = image.as_u8().unwrap();
    assert_eq!(samples[..4], [0, 255, 0, 255]);
    assert!(samples[4..].iter().all(|&v| v == 0));
}

#[test]
fn bc5_signed_decodes_both_channels() {
    let mut blocks = SNORM_BLOCK.to_vec();
    blocks.extend_from_slice(&[0x7F, 0x81, 0, 0, 0, 0, 0, 0]);
    let image = Decode::new(&dds(*b"BC5S", &blocks)).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgb);
    let samples = image.as_u8().unwrap();
    assert_eq!(samples[..6], [0, 255, 0, 255, 255, 0]);
}
