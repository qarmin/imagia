//! JPEG-LS restart intervals, HP colour transforms, mapping tables and oversize dimensions: our own round trips, and streams written by CharLS
//! (`tests/data/jpegls/charls_*`, a small program on its C++ API) and Thomas Richter's libjpeg (`thorfdbg_*`,
//! `jpeg -ls <ilv> -c -z <rows>`) from `tests/data/jpeg_lossless/src.ppm`.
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

#[test]
fn mapping_table_continuation_appends_entries() {
    let image = Image::from_u8(4, 2, ColorType::Gray, vec![0, 1, 2, 3, 3, 2, 1, 0]).unwrap();
    let mut bytes = image.encode(Encode::JpegLs).unwrap();
    let lse = |kind: u8, entries: &[u8]| {
        let mut s = vec![0xFF, 0xF8, 0, 0, kind, 1, 1];
        s.extend_from_slice(entries);
        let len = (s.len() - 2) as u16;
        s[2..4].copy_from_slice(&len.to_be_bytes());
        s
    };
    let sos = find(&bytes, &[0xFF, 0xDA]);
    bytes[sos + 6] = 1;
    let mut continued = bytes.clone();
    continued.splice(sos..sos, [lse(2, &[10, 20]), lse(3, &[30, 40])].concat());
    let decoded = Decode::new(&continued).run().unwrap();
    assert_eq!(decoded.samples_u16(), [10, 20, 30, 40, 40, 30, 20, 10]);
    bytes.splice(sos..sos, lse(3, &[30, 40]));
    Decode::new(&bytes).run().unwrap_err();
}

fn data(dir: &str, name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(dir)
            .join(name),
    )
    .unwrap()
}

/// Samples of a binary P5 or P6 file (big-endian above maxval 255).
fn pnm_samples(bytes: &[u8]) -> Vec<u16> {
    let fields: Vec<&[u8]> = bytes.splitn(5, u8::is_ascii_whitespace).collect();
    let number = |i: usize| std::str::from_utf8(fields[i]).unwrap().parse::<usize>().unwrap();
    let n = number(1) * number(2) * if fields[0] == b"P6" { 3 } else { 1 };
    if number(3) > 255 {
        let body = &bytes[bytes.len() - 2 * n..];
        body.as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)).collect()
    } else {
        bytes[bytes.len() - n..].iter().map(|&b| u16::from(b)).collect()
    }
}

#[test]
fn streams_of_other_encoders_decode_to_the_source() {
    let source = pnm_samples(&data("jpeg_lossless", "src.ppm"));
    for name in [
        "charls_hp1.jls",
        "charls_hp2.jls",
        "charls_hp3.jls",
        "thorfdbg_restart_line.jls",
        "thorfdbg_restart_sample.jls",
        "thorfdbg_restart_separate.jls",
    ] {
        let image = Decode::new(&data("jpegls", name)).run().unwrap();
        assert_eq!(image.samples_u16(), source, "{name}");
    }
    for name in ["charls_near3_gray12", "charls_near2_sample"] {
        let image = Decode::new(&data("jpegls", &format!("{name}.jls"))).run().unwrap();
        let charls = pnm_samples(&data("jpegls", &format!("{name}.pnm")));
        assert_eq!(image.samples_u16(), charls, "{name}: CharLS decodes it the same");
    }
    let indices = pnm_samples(&data("jpegls", "indices.pgm"));
    let mapped = Decode::new(&data("jpegls", "charls_mapping16.jls")).run().unwrap();
    assert_eq!(mapped.bits(), 16);
    let expected: Vec<u16> = indices.iter().map(|&i| 3 * i + 7).collect();
    assert_eq!(mapped.samples_u16(), expected);
}

/// CharLS writes a zero width in the frame header and an LSE type 4 segment for sides above 65535.
#[test]
fn charls_oversize_width_segment() {
    let bytes = std::fs::read("tests/data/jpegls/charls_oversize_width.jls").unwrap();
    let limits = imgalifier::Limits {
        max_side: 66000,
        ..imgalifier::Limits::default()
    };
    let image = Decode::new(&bytes).limits(limits).run().unwrap();
    assert_eq!((image.width(), image.height()), (66000, 1));
    let expected: Vec<u16> = (0..1_u32)
        .flat_map(|y| (0..66000_u32).map(move |x| ((x / 6000 * 20 + y * 90) % 256) as u16))
        .collect();
    assert!(image.samples_u16() == expected);
    let info = imgalifier::info(&bytes).unwrap();
    assert_eq!((info.width, info.height), (66000, 1));
    assert!(Decode::new(&bytes).run().is_err(), "the default limits stop at 65535");
}

#[test]
fn oversize_sides_round_trip() {
    let limits = imgalifier::Limits {
        max_side: 70000,
        ..imgalifier::Limits::default()
    };
    for (w, h) in [(70000, 2), (3, 66000)] {
        let image = Image::from_samples(w, h, 8, ColorType::Gray, noisy(w, h, 1, 8, 9)).unwrap();
        let bytes = image.encode(Encode::JpegLs).unwrap();
        assert!(bytes.windows(4).any(|x| x == [0xFF, 0xF8, 0, 12]), "LSE 4 present");
        assert!(Decode::new(&bytes).limits(limits).run().unwrap() == image, "{w}x{h}");
    }
}

#[test]
fn mapping_tables_round_trip() {
    let indices: Vec<u16> = noisy(21, 13, 1, 8, 9);
    let image = Image::from_samples(21, 13, 8, ColorType::Gray, indices.clone()).unwrap();
    let narrow: Vec<u16> = (0..256).map(|i| 255 - i).collect();
    let decoded = Decode::new(&imgalifier::encode_jpegls_mapped(&image, &narrow).unwrap())
        .run()
        .unwrap();
    assert_eq!(decoded.bits(), 8);
    let expected: Vec<u16> = indices.iter().map(|&i| narrow[usize::from(i)]).collect();
    assert_eq!(decoded.samples_u16(), expected);

    let wide_indices = noisy(40, 30, 1, 16, 4).iter().map(|&v| v % 40000).collect::<Vec<_>>();
    let image = Image::from_samples(40, 30, 16, ColorType::Gray, wide_indices.clone()).unwrap();
    let wide: Vec<u16> = (0..40000u32).map(|i| (i * 3 + 7) as u16).collect();
    let bytes = imgalifier::encode_jpegls_mapped(&image, &wide).unwrap();
    assert!(
        bytes.windows(2).filter(|w| *w == [0xFF, 0xF8]).count() >= 2,
        "table split into LSE type 2 and 3"
    );
    let decoded = Decode::new(&bytes).run().unwrap();
    assert_eq!(decoded.bits(), 16);
    let expected: Vec<u16> = wide_indices.iter().map(|&i| wide[usize::from(i)]).collect();
    assert_eq!(decoded.samples_u16(), expected);

    imgalifier::encode_jpegls_mapped(&image, &wide[..100]).unwrap_err();
    imgalifier::encode_jpegls_mapped(&image, &[]).unwrap_err();
}

#[test]
fn point_transform_scales_samples_up() {
    for (channels, color) in [(1, ColorType::Gray), (3, ColorType::Rgb)] {
        let samples = noisy(21, 13, channels, 6, 9);
        let narrow = Image::from_samples(21, 13, 6, color, samples.clone()).unwrap();
        let mut bytes = narrow.encode(Encode::JpegLs).unwrap();
        let sof = find(&bytes, &[0xFF, 0xF7]);
        bytes[sof + 4] = 8;
        let sos = find(&bytes, &[0xFF, 0xDA]);
        let len = usize::from(bytes[sos + 2]) << 8 | usize::from(bytes[sos + 3]);
        bytes[sos + 1 + len] = 2;
        let wide = Decode::new(&bytes).run().unwrap();
        let expected = Image::from_samples(21, 13, 8, color, samples.iter().map(|&v| v << 2).collect()).unwrap();
        assert_eq!(wide, expected, "{channels} channels");
    }
}

#[test]
fn point_transform_encoder_drops_low_bits() {
    for (channels, color) in [(1, ColorType::Gray), (3, ColorType::Rgb)] {
        for (bits, shift) in [(8u8, 2u8), (8, 5), (16, 4), (12, 1)] {
            let samples = noisy(21, 13, channels, bits, 3);
            let image = Image::from_samples(21, 13, bits, color, samples.clone()).unwrap();
            let bytes = imgalifier::encode_jpegls_point_transform(&image, 0, shift).unwrap();
            let expected = Image::from_samples(
                21,
                13,
                bits,
                color,
                samples.iter().map(|&v| v >> shift << shift).collect(),
            )
            .unwrap();
            assert_eq!(
                Decode::new(&bytes).run().unwrap(),
                expected,
                "{channels} ch {bits} bits shift {shift}"
            );
        }
    }
    let image = Image::from_samples(4, 4, 8, ColorType::Gray, vec![0; 16]).unwrap();
    imgalifier::encode_jpegls_point_transform(&image, 0, 7).unwrap_err();
}
