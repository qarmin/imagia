//! `SrgbTransform` against the per-pixel conversions (`to_srgb`, `cmyk_to_srgb`) on matrix, gray and lookup table
//! profiles.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image, SrgbTransform, cmyk_to_srgb, to_srgb};

use crate::icc::{SRGB, gamma, lut16_cmyk, lut16_linear_srgb, profile, rgb_profile, srgb_curve};

const STEP: usize = 15;

fn pixels(channels: usize) -> Vec<u8> {
    let steps: Vec<u8> = (0..=255).step_by(STEP).collect();
    let mut out = Vec::new();
    for &a in &steps {
        for &b in &steps {
            for &c in &steps {
                match channels {
                    1 => out.push(a / 3 + b / 3 + c / 3),
                    3 => out.extend_from_slice(&[a, b, c]),
                    _ => out.extend_from_slice(&[a, b, c, a.wrapping_add(b) / 2]),
                }
            }
        }
    }
    out
}

/// The worst difference between the transform and the per-pixel conversion over a lattice of colours.
fn worst(icc: &[u8], channels: usize) -> u8 {
    let transform = SrgbTransform::new(icc).unwrap();
    assert_eq!(transform.channels(), channels);
    let input = pixels(channels);
    let count = input.len() / channels;
    let mut fast = vec![0; count * 3];
    transform.to_rgb(&input, &mut fast);
    let wide: Vec<u16> = input.iter().map(|&v| u16::from(v)).collect();
    let slow: Vec<u16> = match channels {
        4 => cmyk_to_srgb(count as u32, 1, 8, &wide, icc).unwrap().samples_u16(),
        1 => {
            let image = Image::from_samples(count as u32, 1, 8, ColorType::Gray, wide).unwrap();
            to_srgb(&image, icc)
                .unwrap()
                .samples_u16()
                .iter()
                .flat_map(|&v| [v; 3])
                .collect()
        }
        _ => {
            let image = Image::from_samples(count as u32, 1, 8, ColorType::Rgb, wide).unwrap();
            to_srgb(&image, icc).unwrap().samples_u16()
        }
    };
    fast.iter()
        .zip(&slow)
        .map(|(&a, &b)| (i32::from(a) - i32::from(b)).unsigned_abs() as u8)
        .max()
        .unwrap()
}

#[test]
fn a_matrix_profile_converts_like_to_srgb_within_a_level() {
    let (r, g, b) = SRGB;
    assert!(worst(&rgb_profile(r, g, b, &srgb_curve), 3) <= 1);
    let wide = rgb_profile(
        [0.6097, 0.3111, 0.0195],
        [0.2053, 0.6257, 0.0609],
        [0.1492, 0.0632, 0.7446],
        &|| gamma(2.2),
    );
    assert!(worst(&wide, 3) <= 1);
}

#[test]
fn a_gray_profile_is_one_table() {
    let icc = profile(*b"GRAY", &[(b"kTRC", gamma(1.8))]);
    assert_eq!(worst(&icc, 1), 0);
    let transform = SrgbTransform::new(&icc).unwrap();
    let mut levels = [0, 64, 128, 255];
    assert!(transform.gray_in_place(&mut levels));
    let mut rgb = [0; 12];
    transform.to_rgb(&[0, 64, 128, 255], &mut rgb);
    assert_eq!(rgb.as_chunks::<3>().0.iter().map(|p| p[0]).collect::<Vec<_>>(), levels);
}

#[test]
fn lookup_table_profiles_are_interpolated_on_a_grid_within_two_levels() {
    let rgb = profile(*b"RGB ", &[(b"A2B0", lut16_linear_srgb())]);
    assert!(worst(&rgb, 3) <= 2, "RGB {}", worst(&rgb, 3));
    let cmyk = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    assert!(worst(&cmyk, 4) <= 2, "CMYK {}", worst(&cmyk, 4));
    assert!(!SrgbTransform::new(&cmyk).unwrap().gray_in_place(&mut [0]));
}

#[test]
fn lab_white_black_and_middle_gray_land_on_srgb() {
    let lab = SrgbTransform::lab();
    assert_eq!(lab.channels(), 3);
    let mut rgb = [0; 12];
    // L* 100, 0 and 50 with neutral a* b*, then sRGB red (L* 53.24, a* 80.09, b* 67.20 under D50: 54, 80, 69).
    lab.to_rgb(&[255, 128, 128, 0, 128, 128, 128, 128, 128, 138, 208, 197], &mut rgb);
    let close =
        |got: &[u8], want: [u8; 3], tolerance: u8| got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= tolerance);
    assert!(close(&rgb[..3], [255; 3], 1), "{:?}", &rgb[..3]);
    assert!(close(&rgb[3..6], [0; 3], 1), "{:?}", &rgb[3..6]);
    assert!(close(&rgb[6..9], [119; 3], 2), "{:?}", &rgb[6..9]);
    assert!(rgb[9] > 230 && rgb[10] < 40 && rgb[11] < 40, "{:?}", &rgb[9..]);
}

#[test]
fn a_large_eight_bit_image_goes_through_the_tables_and_keeps_its_alpha() {
    const SIDE: u32 = 300;
    let icc = rgb_profile(
        [0.6097, 0.3111, 0.0195],
        [0.2053, 0.6257, 0.0609],
        [0.1492, 0.0632, 0.7446],
        &|| gamma(2.2),
    );
    let rgba: Vec<u8> = (0..SIDE * SIDE * 4)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 11) as u8)
        .collect();
    let image = Image::from_u8(SIDE, SIDE, ColorType::Rgba, rgba.clone()).unwrap();
    let fast = to_srgb(&image, &icc).unwrap();
    let wide = Image::from_samples(
        SIDE,
        SIDE,
        16,
        ColorType::Rgba,
        rgba.iter().map(|&v| u16::from(v) * 257).collect(),
    )
    .unwrap();
    let exact = to_srgb(&wide, &icc).unwrap().samples_u16();
    let fast = fast.as_u8().unwrap();
    for ((got, want), source) in fast
        .as_chunks::<4>()
        .0
        .iter()
        .zip(exact.as_chunks::<4>().0)
        .zip(rgba.as_chunks::<4>().0)
    {
        assert_eq!(got[3], source[3]);
        for c in 0..3 {
            let want = (u32::from(want[c]) + 128) / 257;
            assert!(u32::from(got[c]).abs_diff(want) <= 1, "{got:?} {want}");
        }
    }
}
