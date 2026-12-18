#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, ErrorKind, Image};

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

#[test]
fn cut_files_of_many_formats_are_truncated() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(64, 64, ColorType::Rgb, data).unwrap();
    let encoders = [
        Encode::Png,
        Encode::Jpeg {
            quality: 80,
            subsampling: imagia::Subsampling::S420,
        },
        Encode::Gif,
        Encode::Webp,
        Encode::Tiff,
        Encode::Bmp,
        Encode::Qoi,
        Encode::Pnm,
        Encode::Dds,
        Encode::Psd,
        Encode::Jxl,
        Encode::JpegLs,
    ];
    for encoder in encoders {
        let Ok(bytes) = image.encode(encoder) else { continue };
        let cut = &bytes[..bytes.len() * 60 / 100];
        assert_eq!(kind(cut), ErrorKind::Truncated, "{encoder:?}");
    }
}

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

fn chunk(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&[&kind, body]).to_be_bytes());
    out
}

fn stored_png(zlib_tail: &[u8], raw: &[u8]) -> Vec<u8> {
    let mut z = vec![0x78, 0x01, 1];
    z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    z.extend_from_slice(raw);
    z.extend_from_slice(zlib_tail);
    let mut ihdr = 4u32.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&4u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(*b"IHDR", &ihdr));
    out.extend(chunk(*b"IDAT", &z));
    out.extend(chunk(*b"IEND", &[]));
    out
}

#[test]
fn a_damaged_zlib_stream_in_an_intact_chunk_is_classified() {
    let raw: Vec<u8> = (0..4).flat_map(|y| [0, y, y, y, y]).collect();
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    let good = ((b << 16) | a).to_be_bytes();
    Decode::new(&stored_png(&good, &raw)).strict(true).run().unwrap();
    let wrong = (((b << 16) | a) ^ 1).to_be_bytes();
    assert_eq!(kind(&stored_png(&wrong, &raw)), ErrorKind::BadChecksum);
    assert_eq!(kind(&stored_png(&[], &raw)), ErrorKind::Truncated);
}

#[cfg(feature = "tiff")]
#[test]
fn a_damaged_deflate_strip_of_tiff_reports_a_checksum_failure() {
    let data: Vec<u8> = (0..32 * 32 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let tiff = Image::from_u8(32, 32, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Tiff)
        .unwrap();
    let kinds: Vec<ErrorKind> = (8..tiff.len())
        .filter_map(|at| {
            let mut damaged = tiff.clone();
            damaged[at] ^= 0x01;
            Decode::new(&damaged).run().err().map(|e| e.kind())
        })
        .collect();
    assert!(kinds.contains(&ErrorKind::BadChecksum), "{kinds:?}");
}
