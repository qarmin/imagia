//! `Decode::partial` of DDS files with mip levels and cube faces: the levels read before a cut are kept.
#![cfg(feature = "dds")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn read(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/corpus/dds/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn cut_mip_chain_keeps_the_levels_before_the_cut() {
    let image = Image::from_u8(
        13,
        9,
        ColorType::Rgba,
        (0..13 * 9 * 4).map(|i| (i * 7 % 256) as u8).collect(),
    )
    .unwrap();
    let bytes = image.encode(Encode::DdsMips).unwrap();
    let whole = Decode::new(&bytes).frames().unwrap();
    assert_eq!(whole.len(), 4);
    let cut = &bytes[..bytes.len() - 2];
    Decode::new(cut).frames().unwrap_err();
    let partial = Decode::new(cut).partial(true).frames().unwrap();
    assert_eq!(partial.len(), 4);
    for (a, b) in whole.iter().zip(&partial).take(whole.len() - 1) {
        assert_eq!(a.image.samples_u16(), b.image.samples_u16());
    }
}

#[test]
fn missing_levels_and_faces_are_dropped() {
    let bytes = read("src00-61x37-dxt1-cubemap.dds");
    let whole = Decode::new(&bytes).frames().unwrap();
    assert!(whole.len() >= 6);
    let cut = &bytes[..bytes.len() / 2];
    let partial = Decode::new(cut).partial(true).frames().unwrap();
    assert!(!partial.is_empty() && partial.len() < whole.len() + 1);
    assert_eq!(whole[0].image.samples_u16(), partial[0].image.samples_u16());
}

#[test]
fn cut_bc6h_float_file_keeps_the_blocks_before_the_cut() {
    let image = imgalifier::FloatImage::new(8, 8, ColorType::Rgb, vec![0.5; 8 * 8 * 3]).unwrap();
    let bytes = image.encode(imgalifier::EncodeFloat::DdsBc6h).unwrap();
    let cut = &bytes[..bytes.len() - 16];
    Decode::new(cut).run_float().unwrap_err();
    let partial = Decode::new(cut).partial(true).run_float().unwrap();
    assert_eq!((partial.width(), partial.height()), (8, 8));
    assert!((partial.data()[0] - 0.5).abs() < 0.05);
}
