//! PKM files with ETC1, ETC2 and EAC textures (from etcpak or random blocks) decode to the same samples as
//! texture2ddecoder (stored as RGBA in `.t2d`, transparent punch-through pixels as black); EAC 11-bit values are
//! compared through their top 8 bits, which is all texture2ddecoder returns.
#![cfg(feature = "pkm")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::legacy::Decode;

fn check(name: &str) {
    let dir = format!("{}/tests/corpus/pkm_etc", env!("CARGO_MANIFEST_DIR"));
    let image = Decode::new(&std::fs::read(format!("{dir}/{name}.pkm")).unwrap())
        .run()
        .unwrap();
    let reference = std::fs::read(format!("{dir}/{name}.t2d")).unwrap();
    let channels = image.channels();
    let ours: Vec<u8> = match image.as_u8() {
        Some(samples) => samples.to_vec(),
        None => image
            .as_u16()
            .expect("8 or 16-bit")
            .iter()
            .map(|&v| (v >> 8) as u8)
            .collect(),
    };
    assert_eq!(ours.len() / channels, reference.len() / 4, "{name}");
    for (i, (o, r)) in ours.chunks(channels).zip(reference.chunks(4)).enumerate() {
        assert_eq!(o, &r[..channels], "{name} pixel {i}");
    }
}

#[test]
fn etc1_and_etc2_rgb() {
    check("etc1");
    check("etc2_rgb");
    check("etc2_rgb_random");
}

#[test]
fn etc2_with_alpha() {
    check("etc2_rgba");
    check("etc2_rgba_random");
    check("etc2_rgba1_random");
}

#[test]
fn eac_r11_and_rg11() {
    check("eac_r11_random");
    check("eac_rg11_random");
}
