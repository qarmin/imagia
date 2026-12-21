//! `imagia::png_text`: text chunks read and written as keyword and value pairs.
#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Image, png_text};

fn tiny_png() -> Vec<u8> {
    Image::from_u8(2, 1, ColorType::Gray, vec![0, 255])
        .unwrap()
        .to_png()
        .unwrap()
}

#[test]
fn written_entries_read_back_and_replace_the_old_value() {
    let png = png_text::write(
        &tiny_png(),
        &[("Thumb::URI", "file:///tmp/a%20b.jpg"), ("Title", "Zażółć")],
    )
    .unwrap();
    let png = png_text::write(
        &png,
        &[("Thumb::MTime", "1700000000"), ("Thumb::URI", "file:///tmp/c.jpg")],
    )
    .unwrap();
    let mut text = png_text::read(&png).unwrap();
    text.sort();
    let expected = [
        ("Thumb::MTime", "1700000000"),
        ("Thumb::URI", "file:///tmp/c.jpg"),
        ("Title", "Zażółć"),
    ];
    assert_eq!(text, expected.map(|(k, v)| (k.to_owned(), v.to_owned())));
    assert_eq!(imagia::decode(&png).unwrap().as_u8().unwrap(), [0, 255]);
}

#[test]
fn compressed_chunks_decode_and_bad_keywords_are_refused() {
    let mut z = b"Comment\0\0".to_vec();
    z.extend(zlib_stored(b"long text"));
    let png = insert_chunk(&tiny_png(), *b"zTXt", &z);
    assert_eq!(
        png_text::read(&png).unwrap(),
        [("Comment".to_owned(), "long text".to_owned())]
    );
    for bad in ["", " lead", "trail ", "two  spaces", &"k".repeat(80), "Zażółć"] {
        png_text::write(&tiny_png(), &[(bad, "v")]).unwrap_err();
    }
    png_text::read(b"not a png").unwrap_err();
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    // a stored zlib stream: header, one final stored block, Adler-32
    let mut out = vec![0x78, 0x01, 1];
    let len = data.len() as u16;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    let (mut a, mut b) = (1u32, 0u32);
    for &d in data {
        a = (a + u32::from(d)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn insert_chunk(png: &[u8], kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let ihdr_end = 8 + 12 + 13;
    let mut out = png[..ihdr_end].to_vec();
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(body);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out.extend_from_slice(&png[ihdr_end..]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
