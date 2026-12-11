#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, ErrorKind, Image};

fn png() -> Vec<u8> {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap()
}

fn kind(bytes: &[u8]) -> ErrorKind {
    Decode::new(bytes).strict(true).run().unwrap_err().kind()
}

#[test]
fn damage_is_classified() {
    let intact = png();
    assert_eq!(kind(b"not an image at all"), ErrorKind::UnknownFormat);
    assert_eq!(kind(&intact[..intact.len() - 20]), ErrorKind::Truncated);
    let mut bad_crc = intact;
    let pos = bad_crc.len() - 20;
    bad_crc[pos] ^= 0xFF;
    assert_eq!(kind(&bad_crc), ErrorKind::BadChecksum);
}
