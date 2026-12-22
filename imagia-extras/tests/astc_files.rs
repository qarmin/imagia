//! ASTC files of astcenc 5.6 (pictures at four footprints, random blocks with dual planes, void extents and
//! illegal encodings) decode to the same RGBA as `astcenc -dl` (`.rgba`, from `tmp/scratch/python/astc/testdata.py`);
//! the sRGB KTX 2.0 twin decodes like `astcenc -ds`, the float decode of HDR pictures and random blocks like
//! `astcenc -dh` (`.f32`).
#![cfg(feature = "astc")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::legacy::{Decode, decode_float};
use imagia::ColorType;
use imagia_extras::Format;

fn read(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/corpus/astc/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn check(name: &str) {
    let bytes = read(name);
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgba, "{name}");
    let reference = read(&format!("{name}.rgba"));
    let ours = image.as_u8().unwrap();
    assert_eq!(ours.len(), reference.len(), "{name}");
    let first = ours.iter().zip(&reference).position(|(a, b)| a != b);
    assert_eq!(first, None, "{name}: first different sample");
}

#[test]
fn astcenc_pictures() {
    assert_eq!(Format::detect(&read("pic_4x4.astc")), Some(Format::Astc));
    for name in ["pic_4x4.astc", "pic_6x5.astc", "pic_8x8.astc", "pic_12x12.astc"] {
        check(name);
    }
}

#[test]
fn random_blocks_with_error_colour() {
    for name in [
        "rand_5x4.astc",
        "rand_12x10.astc",
        "dual_10x6.astc",
        "low_8x5.astc",
        "void_4x4.astc",
    ] {
        check(name);
    }
}

#[cfg(feature = "ktx")]
#[test]
fn srgb_ktx2() {
    check("pic_6x5_srgb.ktx2");
}

#[test]
fn hdr_profile_float_decode() {
    for name in ["hdr_pic_5x5.astc", "hdr_rand_4x4.astc", "hdr_void_8x6.astc"] {
        let image = decode_float(&read(name)).unwrap();
        let reference: Vec<f32> = read(&format!("{name}.f32"))
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| f32::from_le_bytes(c))
            .collect();
        assert_eq!(image.data().len(), reference.len(), "{name}");
        for (i, (&o, &r)) in image.data().iter().zip(&reference).enumerate() {
            assert!(
                o.to_bits() == r.to_bits() || (o.is_nan() && r.is_nan()),
                "{name} sample {i}: {o} vs {r}"
            );
        }
    }
}
