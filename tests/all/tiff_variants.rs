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
