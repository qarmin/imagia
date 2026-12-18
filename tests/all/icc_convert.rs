//! `convert_profile` between synthetic matrix/TRC, gray and lookup table profiles.
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Decode, Encode, Image, Metadata, RenderingIntent, convert_profile, convert_profile_with, embed_metadata,
    to_srgb, to_srgb_with,
};

use crate::icc::{SRGB, gamma, profile, ramp, rgb_profile, srgb_curve};

fn srgb() -> Vec<u8> {
    rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve)
}

fn wide_gamma() -> Vec<u8> {
    rgb_profile([0.5, 0.25, 0.0], [0.3, 0.7, 0.05], [0.1642, 0.05, 0.7749], &|| {
        gamma(2.2)
    })
}

#[test]
fn matrix_profiles_round_trip() {
    let image = Image::from_u8(256, 1, ColorType::Rgb, (0..=255u8).flat_map(|v| [v, v, v]).collect()).unwrap();
    let wide = convert_profile(&image, &srgb(), &wide_gamma()).unwrap();
    assert_ne!(wide.as_u8().unwrap(), image.as_u8().unwrap());
    let back = convert_profile(&wide, &wide_gamma(), &srgb()).unwrap();
    for (a, b) in image.as_u8().unwrap().iter().zip(back.as_u8().unwrap()) {
        assert!(a.abs_diff(*b) <= 3, "{a} vs {b}");
    }
}

#[test]
fn alpha_is_kept_and_a_gray_target_takes_the_luminance() {
    let image = Image::from_u8(2, 1, ColorType::Rgba, vec![255, 255, 255, 7, 0, 0, 0, 200]).unwrap();
    let gray = profile(*b"GRAY", &[(b"kTRC", srgb_curve())]);
    let out = convert_profile(&image, &srgb(), &gray).unwrap();
    assert_eq!(out.color(), ColorType::GrayAlpha);
    let v = out.as_u8().unwrap();
    assert!(v[0] >= 254 && v[1] == 7 && v[2] == 0 && v[3] == 200, "{v:?}");
    let back = convert_profile(&out, &gray, &srgb()).unwrap();
    assert_eq!(back.color(), ColorType::Rgba);
    assert!(back.as_u8().unwrap()[..3].iter().all(|&c| c >= 254));
}

/// A lut16 `B2A0` with XYZ PCS whose output channels are the encoded X, Y and Z themselves.
fn lut16_identity_b2a() -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[3, 3, 2, 0]);
    for i in 0..9 {
        let v: i32 = if i % 4 == 0 { 65536 } else { 0 };
        d.extend_from_slice(&v.to_be_bytes());
    }
    d.extend_from_slice(&2u16.to_be_bytes());
    d.extend_from_slice(&2u16.to_be_bytes());
    let ramp = |d: &mut Vec<u8>, count: usize| {
        for _ in 0..count {
            d.extend_from_slice(&0u16.to_be_bytes());
            d.extend_from_slice(&65535u16.to_be_bytes());
        }
    };
    ramp(&mut d, 3);
    for corner in 0..8usize {
        for axis in [2, 1, 0] {
            let v: u16 = if corner >> axis & 1 == 1 { 65535 } else { 0 };
            d.extend_from_slice(&v.to_be_bytes());
        }
    }
    ramp(&mut d, 3);
    d
}

#[test]
fn b2a_table_receives_the_encoded_pcs() {
    let target = profile(*b"RGB ", &[(b"B2A0", lut16_identity_b2a())]);
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![255, 255, 255, 0, 0, 0]).unwrap();
    let out = convert_profile(&image, &srgb(), &target).unwrap();
    let v = out.as_u8().unwrap();
    let expect = [0.9642, 1.0, 0.8249].map(|c| (c * 32768.0 / 65535.0 * 255.0 + 0.5) as u8);
    for (got, want) in v[..3].iter().zip(expect) {
        assert!(got.abs_diff(want) <= 1, "{v:?} vs {expect:?}");
    }
    assert_eq!(&v[3..], [0, 0, 0]);
}

/// A lut16 `B2A0` with XYZ PCS and one output channel: the encoded Y.
fn lut16_luminance_b2a() -> Vec<u8> {
    lut16_luminance_table(false)
}

fn lut16_luminance_table(inverted: bool) -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[3, 1, 2, 0]);
    for i in 0..9 {
        let v: i32 = if i % 4 == 0 { 65536 } else { 0 };
        d.extend_from_slice(&v.to_be_bytes());
    }
    d.extend_from_slice(&2u16.to_be_bytes());
    d.extend_from_slice(&2u16.to_be_bytes());
    for count in [3, 0] {
        for _ in 0..count {
            d.extend_from_slice(&0u16.to_be_bytes());
            d.extend_from_slice(&65535u16.to_be_bytes());
        }
    }
    for corner in 0..8usize {
        let v: u16 = if (corner >> 1 & 1 == 1) == inverted { 0 } else { 65535 };
        d.extend_from_slice(&v.to_be_bytes());
    }
    for _ in 0..2 {
        d.extend_from_slice(&0u16.to_be_bytes());
        d.extend_from_slice(&65535u16.to_be_bytes());
    }
    d
}

#[test]
fn a_gray_profile_without_ktrc_converts_through_b2a() {
    let target = profile(*b"GRAY", &[(b"B2A0", lut16_luminance_b2a())]);
    let image = Image::from_u8(2, 1, ColorType::Rgba, vec![255, 255, 255, 7, 0, 0, 0, 200]).unwrap();
    let out = convert_profile(&image, &srgb(), &target).unwrap();
    assert_eq!(out.color(), ColorType::GrayAlpha);
    let v = out.as_u8().unwrap();
    let white = (32768.0 / 65535.0 * 255.0 + 0.5) as u8;
    assert!(
        v[0].abs_diff(white) <= 1 && v[1] == 7 && v[2] == 0 && v[3] == 200,
        "{v:?}"
    );
    let rgb_target = profile(*b"RGB ", &[(b"B2A0", lut16_luminance_b2a())]);
    convert_profile(&image, &srgb(), &rgb_target).unwrap_err();
}

#[test]
fn mismatched_spaces_are_refused() {
    let gray = Image::from_u8(1, 1, ColorType::Gray, vec![9]).unwrap();
    convert_profile(&gray, &srgb(), &srgb()).unwrap_err();
    convert_profile(&ramp(), &srgb(), b"not a profile").unwrap_err();
    let cmyk_target = profile(*b"CMYK", &[(b"B2A0", lut16_identity_b2a())]);
    convert_profile(&ramp(), &srgb(), &cmyk_target).unwrap_err();
}

#[test]
fn the_rendering_intent_picks_the_table() {
    let target = profile(
        *b"GRAY",
        &[
            (b"B2A0", lut16_luminance_table(false)),
            (b"B2A1", lut16_luminance_table(true)),
        ],
    );
    let image = Image::from_u8(1, 1, ColorType::Rgb, vec![255, 255, 255]).unwrap();
    let gray = |intent| {
        convert_profile_with(&image, &srgb(), &target, intent)
            .unwrap()
            .as_u8()
            .unwrap()[0]
    };
    let white = (32768.0 / 65535.0 * 255.0 + 0.5) as u8;
    assert!(gray(RenderingIntent::Perceptual).abs_diff(white) <= 1);
    assert_eq!(gray(RenderingIntent::Saturation), gray(RenderingIntent::Perceptual));
    assert!(gray(RenderingIntent::RelativeColorimetric).abs_diff(255 - white) <= 1);
    assert_eq!(
        convert_profile(&image, &srgb(), &target).unwrap().as_u8().unwrap()[0],
        gray(RenderingIntent::Perceptual)
    );
}

#[test]
fn absolute_colorimetric_scales_by_the_media_white_points() {
    let warm = |white: [f64; 3]| {
        profile(
            *b"RGB ",
            &[
                (b"wtpt", crate::icc::xyz(white)),
                (b"rXYZ", crate::icc::xyz(SRGB.0)),
                (b"gXYZ", crate::icc::xyz(SRGB.1)),
                (b"bXYZ", crate::icc::xyz(SRGB.2)),
                (b"rTRC", srgb_curve()),
                (b"gTRC", srgb_curve()),
                (b"bTRC", srgb_curve()),
            ],
        )
    };
    let source = warm([0.9642 * 0.9, 1.0 * 0.9, 0.8249 * 0.9]);
    let target = warm([0.9642, 1.0, 0.8249]);
    let image = Image::from_u8(1, 1, ColorType::Rgb, vec![200, 200, 200]).unwrap();
    let out = |intent| {
        convert_profile_with(&image, &source, &target, intent)
            .unwrap()
            .as_u8()
            .unwrap()
            .to_vec()
    };
    assert_eq!(out(RenderingIntent::RelativeColorimetric), [200, 200, 200]);
    let absolute = out(RenderingIntent::AbsoluteColorimetric);
    assert!(absolute.iter().all(|&v| v < 200), "{absolute:?}");
}

/// A lut16 `A2B1` whose 2x2x2 CLUT is the linear map of the sRGB colorants plus `lift` on every axis.
fn lifted_a2b(lift: f64) -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[3, 3, 2, 0]);
    for i in 0..9 {
        let v: i32 = if i % 4 == 0 { 65536 } else { 0 };
        d.extend_from_slice(&v.to_be_bytes());
    }
    d.extend_from_slice(&2u16.to_be_bytes());
    d.extend_from_slice(&2u16.to_be_bytes());
    let ramp = |d: &mut Vec<u8>| {
        for _ in 0..3 {
            d.extend_from_slice(&0u16.to_be_bytes());
            d.extend_from_slice(&65535u16.to_be_bytes());
        }
    };
    ramp(&mut d);
    let columns = <[[f64; 3]; 3]>::from(SRGB);
    for corner in 0..8usize {
        let on = [corner >> 2 & 1, corner >> 1 & 1, corner & 1];
        for axis in 0..3 {
            let v: f64 = (0..3).map(|c| on[c] as f64 * columns[c][axis]).sum::<f64>() * (1.0 - lift) + lift;
            d.extend_from_slice(&((v * 32768.0).round().min(65535.0) as u16).to_be_bytes());
        }
    }
    ramp(&mut d);
    d
}

#[test]
fn black_point_compensation_maps_the_source_black_to_the_target_black() {
    let source = profile(*b"RGB ", &[(b"A2B1", lifted_a2b(0.1))]);
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![0, 0, 0, 255, 255, 255]).unwrap();
    let out = |intent| {
        convert_profile_with(&image, &source, &srgb(), intent)
            .unwrap()
            .as_u8()
            .unwrap()
            .to_vec()
    };
    let plain = out(RenderingIntent::RelativeColorimetric);
    assert!(plain[..3].iter().all(|&v| v > 40), "{plain:?}");
    let compensated = out(RenderingIntent::RelativeColorimetricBlackPoint);
    assert!(compensated[..3].iter().all(|&v| v <= 1), "{compensated:?}");
    assert!(compensated[3..].iter().all(|&v| v >= 254), "{compensated:?}");
    let matrix = convert_profile_with(
        &image,
        &srgb(),
        &srgb(),
        RenderingIntent::RelativeColorimetricBlackPoint,
    )
    .unwrap();
    assert_eq!(matrix, image);
}

#[test]
fn to_srgb_with_applies_the_intent_adjustments() {
    let source = profile(*b"RGB ", &[(b"A2B1", lifted_a2b(0.1))]);
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![0, 0, 0, 255, 255, 255]).unwrap();
    let plain = to_srgb_with(&image, &source, RenderingIntent::RelativeColorimetric).unwrap();
    assert!(plain.as_u8().unwrap()[..3].iter().all(|&v| v > 40));
    let compensated = to_srgb_with(&image, &source, RenderingIntent::RelativeColorimetricBlackPoint).unwrap();
    let px = compensated.as_u8().unwrap();
    assert!(px[..3].iter().all(|&v| v <= 1), "{px:?}");
    assert!(px[3..].iter().all(|&v| v >= 254), "{px:?}");
    assert_eq!(
        to_srgb(&image, &source).unwrap(),
        to_srgb_with(&image, &source, RenderingIntent::Perceptual).unwrap()
    );
}

#[test]
fn to_srgb_with_absolute_scales_by_the_media_white() {
    let warm = profile(
        *b"RGB ",
        &[
            (b"wtpt", crate::icc::xyz([0.9642 * 0.9, 0.9, 0.8249 * 0.9])),
            (b"rXYZ", crate::icc::xyz(SRGB.0)),
            (b"gXYZ", crate::icc::xyz(SRGB.1)),
            (b"bXYZ", crate::icc::xyz(SRGB.2)),
            (b"rTRC", srgb_curve()),
            (b"gTRC", srgb_curve()),
            (b"bTRC", srgb_curve()),
        ],
    );
    let image = Image::from_u8(1, 1, ColorType::Rgb, vec![200, 200, 200]).unwrap();
    let relative = to_srgb_with(&image, &warm, RenderingIntent::RelativeColorimetric).unwrap();
    assert_eq!(relative, image);
    let absolute = to_srgb_with(&image, &warm, RenderingIntent::AbsoluteColorimetric).unwrap();
    assert!(absolute.as_u8().unwrap().iter().all(|&v| v < 200));
}

#[test]
fn decode_takes_the_rendering_intent_for_the_embedded_profile() {
    let source = profile(*b"RGB ", &[(b"A2B1", lifted_a2b(0.1))]);
    let png = Image::from_u8(1, 1, ColorType::Rgb, vec![0, 0, 0])
        .unwrap()
        .encode(Encode::Png)
        .unwrap();
    let tagged = embed_metadata(
        &png,
        &Metadata {
            icc: Some(source),
            ..Metadata::default()
        },
    )
    .unwrap();
    let black = |intent| {
        Decode::new(&tagged)
            .to_srgb(true)
            .rendering_intent(intent)
            .run()
            .unwrap()
            .as_u8()
            .unwrap()
            .to_vec()
    };
    assert!(black(RenderingIntent::RelativeColorimetric).iter().all(|&v| v > 40));
    assert!(
        black(RenderingIntent::RelativeColorimetricBlackPoint)
            .iter()
            .all(|&v| v <= 1)
    );
}
