//! `convert_profile_with` and `to_srgb_with` on the cases where the ICC specification and lcms agree on one answer: the matrix of
//! a lookup table, neutral grays, and the black and white points of the rendering intents.
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Image, RenderingIntent, SrgbTransform, cmyk_to_srgb_with, convert_profile, convert_profile_with,
    to_srgb_with,
};

use crate::icc::{SRGB, profile, rgb_profile, srgb_curve, xyz};

const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
const D65: [f64; 3] = [0.9505, 1.0, 1.0891];
const REFERENCE_BLACK: f64 = 0.003_473_1;
const IDENTITY: [f64; 3] = [1.0; 3];
/// XYZ 1.0 in the 16-bit encoding of the connection space.
const XYZ_ONE: f64 = 32768.0 / 65535.0;

/// A `mft2` table with two grid points per input, a diagonal matrix and linear curves; `node` gives the outputs of a corner.
fn lut16(inputs: usize, outputs: usize, diagonal: [f64; 3], node: impl Fn(&[usize]) -> Vec<f64>) -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[inputs as u8, outputs as u8, 2, 0]);
    for i in 0..9 {
        let v = if i % 4 == 0 { diagonal[i / 4] } else { 0.0 };
        d.extend_from_slice(&((v * 65536.0).round() as i32).to_be_bytes());
    }
    d.extend_from_slice(&[0, 2, 0, 2]);
    let linear = |count: usize| [0, 0, 255, 255].repeat(count);
    d.extend(linear(inputs));
    for corner in 0..1usize << inputs {
        let on: Vec<usize> = (0..inputs).rev().map(|axis| corner >> axis & 1).collect();
        let values = node(&on);
        assert_eq!(values.len(), outputs);
        for v in values {
            d.extend_from_slice(&((v * 65535.0).round() as u16).to_be_bytes());
        }
    }
    d.extend(linear(outputs));
    d
}

fn with_header(mut icc: Vec<u8>, version: u8, class: [u8; 4]) -> Vec<u8> {
    icc[8] = version;
    icc[12..16].copy_from_slice(&class);
    icc
}

fn srgb() -> Vec<u8> {
    rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve)
}

fn rgb(values: &[u8]) -> Image {
    Image::from_u8(values.len() as u32 / 3, 1, ColorType::Rgb, values.to_vec()).unwrap()
}

fn inks(values: [u8; 4]) -> Image {
    Image::from_u8(1, 1, ColorType::Cmyk, values.to_vec()).unwrap()
}

#[test]
fn the_matrix_of_an_output_table_is_applied_to_xyz() {
    let table = lut16(3, 3, [0.5, 1.0, 1.5], |on| on.iter().map(|&v| v as f64).collect());
    let target = profile(*b"RGB ", &[(b"B2A0", table)]);
    let out = convert_profile(&rgb(&[255; 3]), &srgb(), &target).unwrap();
    let expected = [0.5, 1.0, 1.5].map(|m| m * XYZ_ONE * 255.0);
    for ((got, scaled), white) in out.as_u8().unwrap().iter().zip(expected).zip(D50) {
        assert!((f64::from(*got) - scaled * white).abs() <= 1.0, "{out:?}");
    }
}

/// Only the corner with every input on is bright, so a product of the three weights would darken the grays.
#[test]
fn grays_follow_the_diagonal_of_an_xyz_table() {
    let to_unit = D50.map(|w| 1.0 / (w * XYZ_ONE));
    let table = lut16(3, 3, to_unit, |on| vec![f64::from(u8::from(on == [1, 1, 1])); 3]);
    let target = profile(*b"RGB ", &[(b"B2A0", table)]);
    let linear_gray = 0.214;
    let out = convert_profile(&rgb(&[127; 3]), &srgb(), &target).unwrap();
    for &v in out.as_u8().unwrap() {
        assert!((f64::from(v) - linear_gray * 255.0).abs() <= 1.5, "{out:?}");
    }
}

fn tagged_with_white(white: [f64; 3]) -> Vec<u8> {
    profile(
        *b"RGB ",
        &[
            (b"wtpt", xyz(white)),
            (b"rXYZ", xyz(SRGB.0)),
            (b"gXYZ", xyz(SRGB.1)),
            (b"bXYZ", xyz(SRGB.2)),
            (b"rTRC", srgb_curve()),
            (b"gTRC", srgb_curve()),
            (b"bTRC", srgb_curve()),
        ],
    )
}

#[test]
fn the_monitor_white_of_an_old_display_profile_does_not_tint_absolute_colours() {
    let image = rgb(&[255, 255, 255, 120, 130, 140]);
    let old = with_header(tagged_with_white(D65), 2, *b"mntr");
    let absolute = RenderingIntent::AbsoluteColorimetric;
    assert_eq!(to_srgb_with(&image, &old, absolute).unwrap(), image);
    assert_eq!(convert_profile_with(&image, &old, &srgb(), absolute).unwrap(), image);
    assert_eq!(convert_profile_with(&image, &srgb(), &old, absolute).unwrap(), image);
    for (version, class) in [(4, *b"mntr"), (2, *b"prtr")] {
        let other = with_header(tagged_with_white(D50.map(|w| w * 0.8)), version, class);
        let white = to_srgb_with(&rgb(&[255; 3]), &other, absolute).unwrap();
        assert!(white.as_u8().unwrap().iter().all(|&v| v < 235), "{white:?}");
    }
}

/// An RGB table from the reference black to white, linear in between.
fn table_from_black(black: f64) -> Vec<u8> {
    let columns = <[[f64; 3]; 3]>::from(SRGB);
    lut16(3, 3, IDENTITY, |on| {
        (0..3)
            .map(|axis| {
                let light: f64 = (0..3).map(|c| on[c] as f64 * columns[c][axis]).sum();
                (light * (1.0 - black) + black * D50[axis]) * XYZ_ONE
            })
            .collect()
    })
}

#[test]
fn the_reference_black_of_a_version_4_table_becomes_black() {
    let icc = profile(*b"RGB ", &[(b"A2B0", table_from_black(REFERENCE_BLACK))]);
    let (old, new) = (with_header(icc.clone(), 2, *b"scnr"), with_header(icc, 4, *b"scnr"));
    let image = rgb(&[0, 0, 0, 255, 255, 255]);
    for intent in [RenderingIntent::Perceptual, RenderingIntent::Saturation] {
        for converted in [
            to_srgb_with(&image, &new, intent).unwrap(),
            convert_profile_with(&image, &new, &srgb(), intent).unwrap(),
        ] {
            let v = converted.as_u8().unwrap();
            assert!(
                v[..3].iter().all(|&v| v <= 1) && v[3..].iter().all(|&v| v >= 254),
                "{v:?}"
            );
        }
        let mut converted = [0; 3];
        SrgbTransform::with_intent(&new, intent)
            .unwrap()
            .to_rgb(&[0; 3], &mut converted);
        assert!(converted.iter().all(|&v| v <= 1), "{converted:?}");
        let kept = to_srgb_with(&image, &old, intent).unwrap();
        assert!(
            kept.as_u8().unwrap()[..3].iter().all(|v| (9..=13).contains(v)),
            "{kept:?}"
        );
    }
    let relative = to_srgb_with(&image, &new, RenderingIntent::RelativeColorimetric).unwrap();
    assert!(
        relative.as_u8().unwrap()[..3].iter().all(|v| (9..=13).contains(v)),
        "{relative:?}"
    );
}

#[test]
fn black_goes_to_the_reference_black_of_a_version_4_output_table() {
    const GAIN: f64 = 100.0;
    let icc = profile(
        *b"RGB ",
        &[
            (b"A2B0", table_from_black(REFERENCE_BLACK)),
            (
                b"B2A0",
                lut16(3, 3, [GAIN; 3], |on| on.iter().map(|&v| v as f64).collect()),
            ),
        ],
    );
    let first = |version| {
        let target = with_header(icc.clone(), version, *b"prtr");
        convert_profile(&rgb(&[0; 3]), &srgb(), &target)
            .unwrap()
            .as_u8()
            .unwrap()[1]
    };
    assert_eq!(first(2), 0);
    let encoded = REFERENCE_BLACK * GAIN * XYZ_ONE * 255.0;
    assert!(
        (f64::from(first(4)) - encoded).abs() <= 1.0,
        "{} against {encoded}",
        first(4)
    );
}

const INK_BLACK: f64 = 0.02;
const KEY_BLACK: f64 = 0.1;

/// A press whose key alone prints a dark gray and all inks together the real black.
fn press(with_output: bool) -> Vec<u8> {
    let input = lut16(4, 3, IDENTITY, |on| {
        let luminance = match (on[3], on[..3].iter().sum::<usize>()) {
            (0, 0) => 1.0,
            (1, 3) => INK_BLACK,
            (1, _) => KEY_BLACK,
            _ => 0.5,
        };
        D50.map(|w| w * luminance * XYZ_ONE).to_vec()
    });
    let mut tags = vec![(b"A2B0", input)];
    if with_output {
        tags.push((
            b"B2A0",
            lut16(3, 4, IDENTITY, |on| vec![f64::from(u8::from(on == [0, 0, 0])); 4]),
        ));
    }
    with_header(profile(*b"CMYK", &tags), 2, *b"prtr")
}

#[test]
fn black_point_compensation_keeps_the_key_lighter_than_all_inks() {
    let intent = RenderingIntent::RelativeColorimetricBlackPoint;
    let expected = {
        let linear = (KEY_BLACK - INK_BLACK) / (1.0 - INK_BLACK);
        (1.055 * linear.powf(1.0 / 2.4) - 0.055) * 255.0
    };
    for press in [press(true), press(false)] {
        let gray = |values: [u8; 4]| {
            let converted = convert_profile_with(&inks(values), &press, &srgb(), intent).unwrap();
            let direct = cmyk_to_srgb_with(1, 1, 8, &values.map(u16::from), &press, intent).unwrap();
            assert!(converted.samples_u16()[1].abs_diff(direct.samples_u16()[1]) <= 1);
            f64::from(direct.as_u8().unwrap()[1])
        };
        assert!(gray([255; 4]) <= 1.0);
        assert!(gray([0; 4]) >= 254.0);
        assert!(
            (gray([0, 0, 0, 255]) - expected).abs() <= 1.0,
            "{} against {expected}",
            gray([0, 0, 0, 255])
        );
    }
}
