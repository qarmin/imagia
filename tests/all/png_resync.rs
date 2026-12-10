#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = !0u32;
    for &b in parts.iter().copied().flatten() {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(kind: [u8; 4], body: &[u8], length: u32) -> Vec<u8> {
    let mut out = length.to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&[&kind, body]).to_be_bytes());
    out
}

fn picture() -> Image {
    let data: Vec<u8> = (0..40 * 30 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(40, 30, ColorType::Rgb, data).unwrap()
}

#[test]
fn chunk_with_a_damaged_length_is_skipped() {
    let image = picture();
    let bytes = image.encode(Encode::Png).unwrap();
    let text = *b"tEXt";
    for length in [0x7FFF_FFF0u32, 3, 1000] {
        let mut copy = bytes[..33].to_vec();
        copy.extend(chunk(text, b"Comment\0damaged length", length));
        copy.extend_from_slice(&bytes[33..]);
        assert!(Decode::new(&copy).run().is_err(), "length {length}");
        let got = Decode::new(&copy).partial(true).run().unwrap();
        assert_eq!(got.samples_u16(), image.samples_u16(), "length {length}");
    }
}

#[test]
fn damaged_length_of_an_idat_chunk_keeps_its_data() {
    let image = picture();
    let mut bytes = image.encode(Encode::Png).unwrap();
    bytes[33..37].copy_from_slice(&0x0010_0000u32.to_be_bytes());
    let got = Decode::new(&bytes).partial(true).run().unwrap();
    assert_eq!(got.samples_u16(), image.samples_u16());
}
