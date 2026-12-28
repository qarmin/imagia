//! TIFF layouts the `tiff` crate does not decode by itself: palettes and packed low bit depths.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Decode};

/// Little-endian TIFF with one strip. `entries` are (tag, type, value) with SHORT/LONG values stored inline.
fn tiff(entries: &[(u16, u16, u32)], strip: &[u8], extra: &[u8]) -> Vec<u8> {
    let ifd_len = 2 + entries.len() * 12 + 4;
    let strip_at = 8 + ifd_len;
    let extra_at = strip_at + strip.len();
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for &(tag, kind, value) in entries {
        let (count, value) = match tag {
            273 => (1, strip_at as u32),
            320 => (extra.len() as u32 / 2, extra_at as u32),
            34675 => (extra.len() as u32, extra_at as u32),
            _ => (1, value),
        };
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(strip);
    out.extend_from_slice(extra);
    out
}

fn entries(width: u32, bits: u32, photometric: u32, strip_len: usize, with_map: bool) -> Vec<(u16, u16, u32)> {
    let mut e = vec![
        (256, 4, width),
        (257, 4, 1),
        (258, 3, bits),
        (259, 3, 1),
        (262, 3, photometric),
        (273, 4, 0),
        (277, 3, 1),
        (278, 4, 1),
        (279, 4, strip_len as u32),
    ];
    if with_map {
        e.push((320, 3, 0));
    }
    e
}

#[test]
fn palette_images_are_expanded() {
    let mut map = vec![0u8; 768 * 2];
    for (i, rgb) in [(0u16, 0u16, 0u16), (0xFFFF, 0, 0), (0, 0xFF00, 0)]
        .into_iter()
        .enumerate()
    {
        for (plane, v) in <[u16; 3]>::from(rgb).into_iter().enumerate() {
            map[(plane * 256 + i) * 2..][..2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let file = tiff(&entries(3, 8, 3, 3, true), &[1, 2, 0], &map);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!(
        (img.color(), img.as_u8().unwrap()),
        (ColorType::Rgb, &[255, 0, 0, 0, 255, 0, 0, 0, 0][..])
    );

    let gray_map: Vec<u8> = (0..768u32)
        .flat_map(|i| ((i % 256) as u16 * 257).to_le_bytes())
        .collect();
    let file = tiff(&entries(2, 8, 3, 2, true), &[7, 200], &gray_map);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!((img.color(), img.as_u8().unwrap()), (ColorType::Gray, &[7, 200][..]));
}

#[test]
fn colour_maps_with_eight_bit_entries_are_not_black() {
    let map: Vec<u8> = (0..768u16)
        .flat_map(|i| (if i < 256 { i } else { 255 - i % 256 }).to_le_bytes())
        .collect();
    let file = tiff(&entries(2, 8, 3, 2, true), &[10, 200], &map);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), [10, 245, 245, 200, 55, 55]);
}

#[test]
fn the_predictor_tag_means_nothing_without_a_compression_that_takes_it() {
    const PREDICTOR: (u16, u16, u32) = (317, 3, 2);
    let row = [10u8, 20, 30, 40];
    let packed = [3u8, 10, 20, 30, 40];
    for (compression, strip) in [(1, &row[..]), (32773, &packed[..])] {
        let mut tags = entries(4, 8, 1, strip.len(), false);
        tags[3].2 = compression;
        tags.push(PREDICTOR);
        let img = Decode::new(&tiff(&tags, strip, &[])).run().unwrap();
        assert_eq!(img.as_u8().unwrap(), row, "compression {compression}");
    }
}

#[test]
fn strips_without_a_stored_size_are_read() {
    let row = [10u8, 20, 30, 40];
    let packed = [3u8, 10, 20, 30, 40];
    for (compression, strip) in [(1, &row[..]), (32773, &packed[..])] {
        let mut tags = entries(4, 8, 1, 0, false);
        tags[3].2 = compression;
        let zero = tiff(&tags, strip, &[]);
        assert_eq!(Decode::new(&zero).run().unwrap().as_u8().unwrap(), row);
        Decode::new(&zero).strict(true).run().unwrap_err();
        tags.pop();
        let missing = tiff(&tags, strip, &[]);
        assert_eq!(Decode::new(&missing).run().unwrap().as_u8().unwrap(), row);
    }
}

/// libtiff keeps the four components of the JPEG as the ink samples, also with an Adobe marker.
#[cfg(feature = "jpeg")]
#[test]
fn cmyk_jpeg_strips_hold_the_inks() {
    let inks = [20u8, 140, 200, 30];
    let expected: Vec<u8> = inks[..3]
        .iter()
        .map(|&ink| ((255 - u32::from(ink)) * (255 - u32::from(inks[3])) / 255) as u8)
        .collect();
    // the encoder stores Adobe style inverted samples, so inverted inks leave the wanted components in the stream
    let stream = imagia::encode_jpeg_cmyk(16, 8, &inks.map(|v| 255 - v).repeat(16 * 8), 95, false).unwrap();
    let mut tags = entries(16, 8, 5, stream.len(), false);
    for (tag, value) in [(257, 8), (259, 7), (277, 4), (278, 8)] {
        tags.iter_mut().find(|t| t.0 == tag).unwrap().2 = value;
    }
    let img = Decode::new(&tiff(&tags, &stream, &[])).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (16, 8, ColorType::Rgb));
    let far = img
        .as_u8()
        .unwrap()
        .iter()
        .zip(expected.iter().cycle())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(far.unwrap() <= 2, "{:?} {expected:?}", &img.as_u8().unwrap()[..3]);
}

#[test]
fn a_side_above_32_bits_is_refused() {
    let mut tags = entries(4, 8, 1, 4, false);
    tags[0] = (256, 4, u32::MAX);
    Decode::new(&tiff(&tags, &[0; 4], &[])).run().unwrap_err();
    let mut big = b"II\x2B\0\x08\0\0\0\x10\0\0\0\0\0\0\0".to_vec();
    big.extend_from_slice(&(tags.len() as u64).to_le_bytes());
    let strip_at = 16 + 8 + tags.len() as u64 * 20 + 8;
    for (tag, _, value) in tags {
        let value = match tag {
            256 => (1 << 32) + 4,
            273 => strip_at,
            _ => u64::from(value),
        };
        big.extend_from_slice(&tag.to_le_bytes());
        big.extend_from_slice(&16u16.to_le_bytes());
        big.extend_from_slice(&1u64.to_le_bytes());
        big.extend_from_slice(&value.to_le_bytes());
    }
    big.extend_from_slice(&[0; 12]);
    let error = Decode::new(&big).run().unwrap_err().to_string();
    assert!(error.contains("missing image size"), "{error}");
}

#[test]
fn packed_low_bit_depths_keep_their_depth() {
    // 4-bit, BlackIsZero: 0x1F is the samples 1 and 15; the row is padded to a byte
    let file = tiff(&entries(3, 4, 1, 2, false), &[0x1F, 0xA0], &[]);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!((img.bits(), img.as_u8().unwrap()), (4, &[1, 15, 10][..]));
    // WhiteIsZero is inverted within the bit depth
    let file = tiff(&entries(3, 4, 0, 2, false), &[0x1F, 0xA0], &[]);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!((img.bits(), img.as_u8().unwrap()), (4, &[14, 0, 5][..]));
    let file = tiff(&entries(8, 1, 0, 1, false), &[0b1010_0000], &[]);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!((img.bits(), img.as_u8().unwrap()), (1, &[0, 1, 0, 1, 1, 1, 1, 1][..]));
}

#[test]
fn tiffcp_variants_decode_like_their_source() {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/tiff");
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiff");
    let decode = |path: std::path::PathBuf| {
        Decode::new(&std::fs::read(&path).unwrap())
            .run()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let variants = [
        ("tiled-lzw-predictor", "rgb-raw"),
        ("tiled-zip-predictor-16bit", "rgb16-lzw"),
        ("float-predictor", "gray-float32"),
        ("g3-1d", "gray1bit-ccitt-g4"),
        ("g3-2d", "gray1bit-ccitt-g4"),
        ("g3-2d-fill", "gray1bit-ccitt-g4"),
        ("g3-1d-fill", "gray1bit-ccitt-g4"),
        ("g4-rows-per-strip-5", "gray1bit-ccitt-g4"),
        ("planar-lzw-strips", "rgb-raw"),
        ("big-endian-16bit-packbits", "rgb16-lzw"),
        ("big-endian-16bit-predictor", "rgb16-lzw"),
        ("fill-order-lsb", "gray-lzw"),
    ];
    for (variant, base) in variants {
        let expected = decode(corpus.join(format!("src00-64x48-{base}.tif")));
        assert_eq!(decode(data.join(format!("{variant}.tif"))), expected, "{variant}");
    }
    #[cfg(feature = "jpeg")]
    {
        let jpeg = decode(data.join("jpeg-tiled.tif"));
        let raw = decode(corpus.join("src00-64x48-rgb-raw.tif"));
        assert_eq!(
            (jpeg.width(), jpeg.height(), jpeg.channels()),
            (raw.width(), raw.height(), 3)
        );
    }
}

#[test]
fn tiled_sgilog_decodes_like_strips() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiff");
    for name in ["sgilog-l16", "sgilog-luv24", "sgilog-luv32"] {
        let decode = |suffix: &str| {
            let path = dir.join(format!("{name}{suffix}.tif"));
            Decode::new(&std::fs::read(&path).unwrap()).run_float().unwrap()
        };
        let (strips, tiles) = (decode(""), decode("-tiled"));
        assert_eq!(
            (tiles.width(), tiles.height()),
            (strips.width(), strips.height()),
            "{name}"
        );
        assert_eq!(tiles.data(), strips.data(), "{name}");
    }
}

#[test]
fn cmyk_inks_of_any_depth_are_converted() {
    let mut e = entries(3, 1, 5, 2, false);
    e.retain(|&(tag, ..)| tag != 277);
    e.insert(6, (277, 3, 4));
    // no ink, cyan, black
    let file = tiff(&e, &[0b0000_1000, 0b0001_0000], &[]);
    let img = Decode::new(&file).run().unwrap();
    assert_eq!((img.color(), img.bits()), (ColorType::Rgb, 1));
    assert_eq!(img.samples_u16(), [1, 1, 1, 0, 1, 1, 0, 0, 0]);
    let info = imagia::info(&file).unwrap();
    assert_eq!((info.bits, info.channels), (1, 3));
}

#[test]
fn cmyk_profile_applies_with_a_fifth_sample() {
    let icc = crate::icc::profile(*b"CMYK", &[(b"A2B0", crate::icc::lut16_cmyk())]);
    let strip = [0, 0, 0, 0, 255, 128, 0, 0, 0, 40, 50, 150, 200, 30, 0];
    let file = |extra_sample: u32| {
        let mut e = entries(3, 8, 5, strip.len(), false);
        e[6].2 = 5;
        e.extend([(338, 3, extra_sample), (34675, 7, 0)]);
        tiff(&e, &strip, &icc)
    };
    let inks: Vec<u16> = strip.chunks(5).flat_map(|p| p[..4].iter().map(|&v| v.into())).collect();
    let wanted = imagia::cmyk_to_srgb(3, 1, 8, &inks, &icc).unwrap().samples_u16();
    // half of the cyan ink is half of the linear red, 188 in sRGB; without the profile it is 127
    assert!(wanted[3].abs_diff(188) <= 2, "{wanted:?}");

    let unspecified = Decode::new(&file(0)).to_srgb(true).run().unwrap();
    assert_eq!(unspecified.color(), ColorType::Rgb);
    assert_eq!(unspecified.samples_u16(), wanted);
    let alpha = Decode::new(&file(2)).to_srgb(true).run().unwrap();
    assert_eq!(alpha.color(), ColorType::Rgba);
    let samples = alpha.samples_u16();
    let (pixels, _) = samples.as_chunks::<4>();
    let rgb: Vec<u16> = pixels.iter().flat_map(|p| p[..3].to_vec()).collect();
    assert_eq!(rgb, wanted);
    assert_eq!([pixels[0][3], pixels[1][3], pixels[2][3]], [255, 40, 0]);
}
