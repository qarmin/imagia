//! DDS files from encoders other than ours (quicktex BC4/BC5, etcpak's bc7enc BC7 with modes 5, 6 and 7) decode to the
//! same samples as bcdec (`imagecodecs.bcn_decode`, stored next to them as `.bcdec`).
#![cfg(feature = "dds")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::Decode;

fn check(name: &str, channels: usize) {
    let dir = format!("{}/tests/data/dds_encoders", env!("CARGO_MANIFEST_DIR"));
    let image = Decode::new(&std::fs::read(format!("{dir}/{name}.dds")).unwrap())
        .run()
        .unwrap();
    let reference = std::fs::read(format!("{dir}/{name}.bcdec")).unwrap();
    let ours = image.as_u8().expect("8-bit");
    let per_pixel = image.channels();
    assert_eq!(ours.len() / per_pixel, reference.len() / channels, "{name}");
    for (i, (o, r)) in ours.chunks(per_pixel).zip(reference.chunks(channels)).enumerate() {
        assert_eq!(&o[..channels], r, "{name} pixel {i}");
    }
}

#[test]
fn quicktex_bc4_and_bc5_match_bcdec() {
    check("quicktex_bc4", 1);
    check("quicktex_bc5", 2);
}

#[test]
fn etcpak_bc7_matches_bcdec() {
    check("etcpak_bc7", 4);
}
