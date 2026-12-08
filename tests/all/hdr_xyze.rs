//! Radiance XYZE pixels are converted to RGB.
#![cfg(feature = "hdr")]
#![allow(clippy::unwrap_used)]

fn file(format: &str, pixel: [u8; 4]) -> Vec<u8> {
    let mut bytes = format!("#?RADIANCE\nFORMAT={format}\n\n-Y 1 +X 1\n").into_bytes();
    bytes.extend_from_slice(&pixel);
    bytes
}

#[test]
fn equal_energy_white_stays_white() {
    let rgbe = imgalifier::decode_float(&file("32-bit_rle_rgbe", [128, 128, 128, 129])).unwrap();
    let xyze = imgalifier::decode_float(&file("32-bit_rle_xyze", [128, 128, 128, 129])).unwrap();
    assert_eq!(rgbe.data(), [1.0, 1.0, 1.0]);
    for (v, w) in xyze.data().iter().zip([1.0f32, 1.0, 1.0]) {
        assert!((v - w).abs() < 1e-5, "{v}");
    }
}

#[test]
fn pure_x_gives_the_first_column_of_radiance_xyz2rgbmat() {
    let x = imgalifier::decode_float(&file("32-bit_rle_xyze", [128, 0, 0, 129])).unwrap();
    for (v, w) in x.data().iter().zip([2.565313f32, -1.022108, 0.074724]) {
        assert!((v - w).abs() < 1e-5, "{v} vs {w}");
    }
}

#[test]
fn other_formats_are_refused() {
    imgalifier::decode_float(&file("32-bit_rle_other", [0; 4])).unwrap_err();
}
