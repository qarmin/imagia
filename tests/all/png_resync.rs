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

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn stored_png(width: u32, height: u32, raw: &[u8]) -> Vec<u8> {
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(60000).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(raw).to_be_bytes());
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(*b"IHDR", &ihdr, 13));
    out.extend(chunk(*b"IDAT", &z, z.len() as u32));
    out.extend(chunk(*b"IEND", &[], 0));
    out
}

#[test]
fn rows_after_an_invalid_filter_type_are_still_decoded() {
    let (w, h) = (16usize, 20usize);
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        raw.extend((0..w).map(|x| (x * 9 + y * 5) as u8));
    }
    let good = stored_png(w as u32, h as u32, &raw);
    raw[10 * (w + 1)] = 9;
    let bytes = stored_png(w as u32, h as u32, &raw);
    Decode::new(&bytes).run().unwrap_err();
    let got = Decode::new(&bytes).partial(true).run().unwrap();
    let want = Decode::new(&good).run().unwrap();
    assert_eq!(got.samples_u16(), want.samples_u16());
}

fn without_ihdr(bytes: &[u8]) -> Vec<u8> {
    let mut copy = bytes[..8].to_vec();
    copy.extend_from_slice(&bytes[33..]);
    copy
}

#[test]
fn missing_ihdr_is_guessed_from_the_image_data() {
    let image = picture();
    let bytes = image.encode(Encode::Png).unwrap();
    let copy = without_ihdr(&bytes);
    Decode::new(&copy).run().unwrap_err();
    let got = Decode::new(&copy).partial(true).run().unwrap();
    assert_eq!((got.width(), got.height(), got.color()), (40, 30, ColorType::Rgb));
    assert_eq!(got.samples_u16(), image.samples_u16());
}

#[test]
fn damaged_ihdr_is_guessed_from_the_image_data() {
    let image = picture();
    let mut bytes = image.encode(Encode::Png).unwrap();
    bytes[16..24].fill(0xFF);
    bytes[24] = 3;
    let got = Decode::new(&bytes).partial(true).run().unwrap();
    assert_eq!((got.width(), got.height()), (40, 30));
    assert_eq!(got.samples_u16(), image.samples_u16());
}

#[test]
fn missing_ihdr_of_a_rgba_file_is_guessed() {
    let data: Vec<u8> = (0..31 * 20 * 4).map(|i| (i * 13 % 247) as u8).collect();
    let image = Image::from_u8(31, 20, ColorType::Rgba, data).unwrap();
    let copy = without_ihdr(&image.encode(Encode::Png).unwrap());
    let got = Decode::new(&copy).partial(true).run().unwrap();
    assert_eq!((got.width(), got.height(), got.color()), (31, 20, ColorType::Rgba));
    assert_eq!(got.samples_u16(), image.samples_u16());
}
