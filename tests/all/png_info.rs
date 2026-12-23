//! `info` of a PNG reads the chunks before the first `IDAT` and must describe exactly what `decode` returns.
#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Image, Info};

const SIGNATURE_LEN: usize = 8;
const IHDR_CHUNK_LEN: usize = 25;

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
    let mut out = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&[&kind, body]).to_be_bytes());
    out
}

fn after_ihdr(png: &[u8], inserted: &[u8]) -> Vec<u8> {
    let at = SIGNATURE_LEN + IHDR_CHUNK_LEN;
    [&png[..at], inserted, &png[at..]].concat()
}

fn decoded_info(bytes: &[u8]) -> Info {
    let image = imagia::decode(bytes).unwrap();
    Info {
        format: imagia::Format::Png,
        width: image.width(),
        height: image.height(),
        bits: image.bits(),
        channels: image.channels(),
    }
}

fn samples(count: u32, modulo: u32) -> impl Iterator<Item = u32> {
    (0..count).map(move |i| (i * 37 + i / 5) % modulo)
}

fn variants() -> Vec<(&'static str, Vec<u8>)> {
    let (w, h) = (13u32, 7u32);
    let n = w * h;
    let encode = |image: Image| image.encode(Encode::Png).unwrap();
    let u8s = |channels: u32, modulo: u32| samples(n * channels, modulo).map(|v| v as u8).collect::<Vec<_>>();
    let u16s = |channels: u32| samples(n * channels, 65_521).map(|v| v as u16).collect::<Vec<_>>();
    let gray8 = encode(Image::from_u8(w, h, ColorType::Gray, u8s(1, 256)).unwrap());
    let rgb8 = encode(Image::from_u8(w, h, ColorType::Rgb, u8s(3, 256)).unwrap());
    let mut variants = vec![
        ("gray 8", gray8.clone()),
        (
            "gray 16",
            encode(Image::from_u16(w, h, 16, ColorType::Gray, u16s(1)).unwrap()),
        ),
        (
            "gray alpha 8",
            encode(Image::from_u8(w, h, ColorType::GrayAlpha, u8s(2, 256)).unwrap()),
        ),
        ("rgb 8", rgb8.clone()),
        (
            "rgba 16",
            encode(Image::from_u16(w, h, 16, ColorType::Rgba, u16s(4)).unwrap()),
        ),
        (
            "palette",
            encode(Image::from_u8(w, h, ColorType::Rgb, u8s(3, 3)).unwrap()),
        ),
        (
            "palette with alpha",
            encode(Image::from_u8(w, h, ColorType::Rgba, u8s(4, 2)).unwrap()),
        ),
        (
            "interlaced rgba",
            Image::from_u8(w, h, ColorType::Rgba, u8s(4, 256))
                .unwrap()
                .encode(Encode::PngInterlaced)
                .unwrap(),
        ),
        (
            "gray 8 with a colour key",
            after_ihdr(&gray8, &chunk(*b"tRNS", &[0, 9])),
        ),
        (
            "rgb 8 with a colour key",
            after_ihdr(&rgb8, &chunk(*b"tRNS", &[0, 1, 0, 2, 0, 3])),
        ),
        ("rgb 8 with a short tRNS", after_ihdr(&rgb8, &chunk(*b"tRNS", &[0, 1]))),
    ];
    for bits in [1u8, 2, 4] {
        let gray = samples(n, 1 << bits).map(|v| v as u16).collect();
        let image = Image::from_samples(w, h, bits, ColorType::Gray, gray).unwrap();
        variants.push(("low depth gray", encode(image)));
    }
    variants
}

#[test]
fn info_describes_what_decode_returns() {
    for (name, bytes) in variants() {
        assert_eq!(imagia::info(&bytes).unwrap(), decoded_info(&bytes), "{name}");
    }
}

#[test]
fn info_needs_only_the_chunks_before_the_image_data() {
    let png = Image::from_u8(64, 48, ColorType::Rgba, vec![7; 64 * 48 * 4])
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let idat = png.windows(4).position(|kind| kind == b"IDAT").unwrap();
    let error = imagia::info(&png[..idat]).unwrap_err();
    assert!(error.to_string().contains("no image data"), "{error}");
    assert_eq!(imagia::info(&png[..idat + 4]).unwrap(), decoded_info(&png));
    imagia::decode(&png[..idat + 6]).unwrap_err();
}

#[test]
fn info_rejects_what_decode_rejects_in_the_header() {
    let (w, h) = (17u32, 16u32);
    let distinct = (0..w * h).flat_map(|i| [(i % 256) as u8, (i / 256) as u8, 0]).collect();
    let rgb8 = Image::from_u8(w, h, ColorType::Rgb, distinct)
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let mut bad_crc = rgb8.clone();
    bad_crc[SIGNATURE_LEN + 8] ^= 1;
    let mut palette_without_plte = after_ihdr(&rgb8, &[]);
    palette_without_plte[SIGNATURE_LEN + 8 + 9] = 3;
    let at = SIGNATURE_LEN + 8;
    let ihdr = palette_without_plte[at..at + 13].to_vec();
    palette_without_plte.splice(at + 13..at + 17, crc32(&[b"IHDR", &ihdr]).to_be_bytes());
    for (name, bytes) in [
        ("bad CRC", bad_crc),
        ("palette without PLTE", palette_without_plte),
        (
            "second IHDR",
            after_ihdr(&rgb8, &rgb8[SIGNATURE_LEN..SIGNATURE_LEN + IHDR_CHUNK_LEN]),
        ),
    ] {
        assert!(imagia::decode(&bytes).is_err(), "{name}");
        assert!(imagia::info(&bytes).is_err(), "{name}");
    }
}

/// Only the low bits of the key count, whatever the unused high ones hold, as in libpng.
#[test]
fn unused_high_bits_of_a_colour_key_are_ignored() {
    let gray = Image::from_u8(3, 1, ColorType::Gray, vec![8, 9, 10]).unwrap();
    let keyed = after_ihdr(&gray.encode(Encode::Png).unwrap(), &chunk(*b"tRNS", &[0x40, 9]));
    assert_eq!(
        imagia::decode(&keyed).unwrap().as_u8().unwrap(),
        [8, 255, 9, 0, 10, 255],
        "8 bits"
    );
    let low = Image::from_samples(3, 1, 2, ColorType::Gray, vec![0, 1, 3]).unwrap();
    let keyed = after_ihdr(&low.encode(Encode::Png).unwrap(), &chunk(*b"tRNS", &[0, 0b101]));
    assert_eq!(
        imagia::decode(&keyed).unwrap().as_u8().unwrap(),
        [0, 255, 85, 0, 255, 255],
        "2 bits"
    );
}

#[test]
fn an_animation_header_without_frames_is_a_still_picture() {
    let png = Image::from_u8(2, 1, ColorType::Gray, vec![5, 250])
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    for (name, frame_count) in [("no frames", 0u8), ("no frame control", 2)] {
        let animated = after_ihdr(&png, &chunk(*b"acTL", &[0, 0, 0, frame_count, 0, 0, 0, 0]));
        let frames = imagia::Decode::new(&animated).frames().unwrap();
        assert_eq!(frames.len(), 1, "{name}");
        assert_eq!(frames[0].image, imagia::decode(&png).unwrap(), "{name}");
        assert_eq!(imagia::frame_count(&animated).unwrap(), 1, "{name}");
    }
}
