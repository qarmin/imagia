//! JPEG-LS restart intervals, HP colour transforms and mapping tables, written without a reference stream: only our own
//! encoder and hand-patched streams (not compiled yet; the semantics follow T.87 from memory).
#![cfg(feature = "jpeg-ls")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn noisy(w: u32, h: u32, channels: usize, bits: u8, seed: u64) -> Vec<u16> {
    let mut s = seed;
    let max = (1u32 << bits) - 1;
    (0..w as usize * h as usize * channels)
        .map(|i| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let flat = (i / channels / w as usize / 4).is_multiple_of(2);
            let base = if flat { 7 } else { (s >> 33) as u32 };
            (base % (max + 1)) as u16
        })
        .collect()
}

fn find(bytes: &[u8], pattern: &[u8]) -> usize {
    bytes.windows(pattern.len()).position(|w| w == pattern).unwrap()
}

#[test]
fn restart_intervals_round_trip() {
    for (channels, color) in [(1, ColorType::Gray), (3, ColorType::Rgb)] {
        for bits in [8u8, 12] {
            for rows in [1u16, 2, 3, 7, 100] {
                let image = Image::from_samples(23, 19, bits, color, noisy(23, 19, channels, bits, 5)).unwrap();
                let bytes = image.encode(Encode::JpegLsRestart { near: 0, rows }).unwrap();
                assert!(
                    bytes.windows(4).any(|w| w == [0xFF, 0xDD, 0, 4]) || rows > 255,
                    "DRI present"
                );
                assert_eq!(
                    Decode::new(&bytes).run().unwrap(),
                    image,
                    "{channels} channels {bits} bits rows {rows}"
                );
                let markers = (19 - 1) / usize::from(rows);
                if markers > 0 {
                    assert!(bytes.windows(2).any(|w| w == [0xFF, 0xD0]), "RST0 present");
                }
            }
        }
    }
}

#[test]
fn restart_markers_are_required() {
    let image = Image::from_samples(16, 8, 8, ColorType::Gray, noisy(16, 8, 1, 8, 9)).unwrap();
    let mut bytes = image.encode(Encode::JpegLsRestart { near: 0, rows: 2 }).unwrap();
    let at = find(&bytes, &[0xFF, 0xD0]);
    bytes[at + 1] = 0x00;
    if let Ok(decoded) = Decode::new(&bytes).run() {
        assert_ne!(decoded, image);
    }
}

#[test]
fn hp_transforms_round_trip() {
    for transform in 1..=3u8 {
        for bits in [2u8, 8, 12, 16] {
            let image = Image::from_samples(21, 13, bits, ColorType::Rgb, noisy(21, 13, 3, bits, 3)).unwrap();
            let bytes = image.encode(Encode::JpegLsHp { near: 0, transform }).unwrap();
            assert!(bytes.windows(5).any(|w| w == [b'm', b'r', b'f', b'x', transform]));
            assert_eq!(Decode::new(&bytes).run().unwrap(), image, "HP{transform} {bits} bits");
        }
    }
    let gray = Image::from_u8(4, 4, ColorType::Gray, vec![1; 16]).unwrap();
    gray.encode(Encode::JpegLsHp { near: 0, transform: 1 }).unwrap_err();
    let rgb = Image::from_u8(4, 4, ColorType::Rgb, vec![1; 48]).unwrap();
    rgb.encode(Encode::JpegLsHp { near: 0, transform: 4 }).unwrap_err();
}

#[test]
fn mapping_table_is_applied_to_the_samples() {
    let index: Vec<u8> = (0..64).map(|i| (i * 5 % 4) as u8).collect();
    let image = Image::from_u8(8, 8, ColorType::Gray, index.clone()).unwrap();
    let mut bytes = image.encode(Encode::JpegLs).unwrap();
    let palette: [u8; 4] = [10, 80, 160, 250];

    let mut lse = vec![0xFF, 0xF8, 0, 0, 2, 1, 1];
    lse.extend_from_slice(&palette);
    let len = (lse.len() - 2) as u16;
    lse[2..4].copy_from_slice(&len.to_be_bytes());

    let sos = find(&bytes, &[0xFF, 0xDA]);
    bytes[sos + 6] = 1;
    bytes.splice(sos..sos, lse);

    let expected: Vec<u8> = index.iter().map(|&i| palette[usize::from(i)]).collect();
    let decoded = Decode::new(&bytes).run().unwrap();
    assert_eq!(decoded, Image::from_u8(8, 8, ColorType::Gray, expected).unwrap());

    let mut short = bytes.clone();
    let at = find(&short, &[0xFF, 0xF8]);
    short.splice(at..at + 2 + 2 + 3 + 4, []);
    Decode::new(&short).run().unwrap_err();
}

#[test]
fn sixteen_bit_mapping_table_gives_a_16_bit_image() {
    let image = Image::from_u8(4, 2, ColorType::Gray, vec![0, 1, 2, 3, 3, 2, 1, 0]).unwrap();
    let mut bytes = image.encode(Encode::JpegLs).unwrap();
    let values: [u16; 4] = [0, 1000, 40000, 65535];
    let mut lse = vec![0xFF, 0xF8, 0, 0, 2, 1, 2];
    for v in values {
        lse.extend_from_slice(&v.to_be_bytes());
    }
    let len = (lse.len() - 2) as u16;
    lse[2..4].copy_from_slice(&len.to_be_bytes());
    let sos = find(&bytes, &[0xFF, 0xDA]);
    bytes[sos + 6] = 1;
    bytes.splice(sos..sos, lse);
    let decoded = Decode::new(&bytes).run().unwrap();
    assert_eq!(decoded.bits(), 16);
    assert_eq!(decoded.samples_u16(), [0, 1000, 40000, 65535, 65535, 40000, 1000, 0]);
}
