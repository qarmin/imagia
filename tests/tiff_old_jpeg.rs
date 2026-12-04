//! Old-style JPEG in TIFF (compression 6) with an interchange stream.
#![cfg(all(feature = "tiff", feature = "jpeg"))]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Encode, Image, Subsampling};

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

fn tiff_with(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    let ifd_at = 8usize;
    let entries = 9u16;
    let after_ifd = ifd_at + 2 + 12 * usize::from(entries) + 4;
    let bits_at = after_ifd;
    let jpeg_at = bits_at + 6;
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&(ifd_at as u32).to_le_bytes());
    out.extend_from_slice(&entries.to_le_bytes());
    entry(&mut out, 256, 4, 1, width);
    entry(&mut out, 257, 4, 1, height);
    entry(&mut out, 258, 3, 3, bits_at as u32);
    entry(&mut out, 259, 3, 1, 6);
    entry(&mut out, 262, 3, 1, 6);
    entry(&mut out, 277, 3, 1, 3);
    entry(&mut out, 278, 4, 1, height);
    entry(&mut out, 513, 4, 1, jpeg_at as u32);
    entry(&mut out, 514, 4, 1, jpeg.len() as u32);
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    out.extend_from_slice(jpeg);
    out
}

#[test]
fn interchange_stream_is_decoded_like_the_jpeg() {
    let data: Vec<u8> = (0..16 * 16 * 3).map(|i| ((i * 7) ^ (i / 5)) as u8).collect();
    let image = Image::from_u8(16, 16, ColorType::Rgb, data).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let tiff = tiff_with(&jpeg, 16, 16);
    assert_eq!(imgalifier::decode(&tiff).unwrap(), imgalifier::decode(&jpeg).unwrap());
    let wrong_size = tiff_with(&jpeg, 20, 16);
    imgalifier::decode(&wrong_size).unwrap_err();
    let mut without = tiff.clone();
    without[8 + 2 + 12 * 7..][..2].copy_from_slice(&999u16.to_le_bytes());
    imgalifier::decode(&without).unwrap_err();
}
