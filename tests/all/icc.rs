//! ICC to sRGB conversion with synthetic matrix/TRC profiles.
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Image, to_srgb};

fn xyz(v: [f64; 3]) -> Vec<u8> {
    let mut d = b"XYZ \0\0\0\0".to_vec();
    for c in v {
        d.extend_from_slice(&((c * 65536.0).round() as i32).to_be_bytes());
    }
    d
}

fn para(g: f64, a: f64, b: f64, c: f64, d: f64) -> Vec<u8> {
    let mut v = b"para\0\0\0\0".to_vec();
    v.extend_from_slice(&[0, 3, 0, 0]);
    for p in [g, a, b, c, d] {
        v.extend_from_slice(&((p * 65536.0).round() as i32).to_be_bytes());
    }
    v
}

fn gamma(g: f64) -> Vec<u8> {
    let mut v = b"curv\0\0\0\0".to_vec();
    v.extend_from_slice(&1u32.to_be_bytes());
    v.extend_from_slice(&((g * 256.0).round() as u16).to_be_bytes());
    v.extend_from_slice(&[0, 0]);
    v
}

fn profile(space: [u8; 4], tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    let mut table = Vec::new();
    let data_start = 128 + 4 + 12 * tags.len();
    for (sig, data) in tags {
        table.extend_from_slice(*sig);
        table.extend_from_slice(&((data_start + body.len()) as u32).to_be_bytes());
        table.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    let mut out = vec![0u8; 128];
    out[16..20].copy_from_slice(&space);
    out[20..24].copy_from_slice(b"XYZ ");
    out[36..40].copy_from_slice(b"acsp");
    out.extend_from_slice(&(tags.len() as u32).to_be_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&body);
    let size = out.len() as u32;
    out[..4].copy_from_slice(&size.to_be_bytes());
    out
}

fn srgb_curve() -> Vec<u8> {
    para(2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045)
}

fn rgb_profile(r: [f64; 3], g: [f64; 3], b: [f64; 3], trc: &dyn Fn() -> Vec<u8>) -> Vec<u8> {
    profile(
        *b"RGB ",
        &[
            (b"rXYZ", xyz(r)),
            (b"gXYZ", xyz(g)),
            (b"bXYZ", xyz(b)),
            (b"rTRC", trc()),
            (b"gTRC", trc()),
            (b"bTRC", trc()),
        ],
    )
}

const SRGB: ([f64; 3], [f64; 3], [f64; 3]) = (
    [0.436_074_7, 0.222_504_5, 0.013_932_2],
    [0.385_064_9, 0.716_878_6, 0.097_104_5],
    [0.143_080_4, 0.060_616_9, 0.714_173_3],
);

fn ramp() -> Image {
    let data: Vec<u8> = (0..=255u8).flat_map(|v| [v, 255 - v, v / 2]).collect();
    Image::from_u8(256, 1, ColorType::Rgb, data).unwrap()
}

#[test]
fn srgb_profile_is_the_identity() {
    let icc = rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve);
    let image = ramp();
    let out = to_srgb(&image, &icc).unwrap();
    for (a, b) in image.as_u8().unwrap().iter().zip(out.as_u8().unwrap()) {
        assert!(a.abs_diff(*b) <= 1, "{a} vs {b}");
    }
}

#[test]
fn display_p3_keeps_grays_and_clips_red() {
    let icc = rgb_profile(
        [0.515_1, 0.241_2, -0.001_1],
        [0.292_0, 0.692_2, 0.041_9],
        [0.157_1, 0.066_6, 0.784_1],
        &srgb_curve,
    );
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![128, 128, 128, 255, 0, 0]).unwrap();
    let out = to_srgb(&image, &icc).unwrap();
    let px = out.as_u8().unwrap();
    assert!(px[..3].iter().all(|&v| v.abs_diff(128) <= 2), "{px:?}");
    assert_eq!(&px[3..], &[255, 0, 0]);
}

#[test]
fn gamma_22_gray_and_alpha_are_handled() {
    let icc = profile(*b"GRAY", &[(b"kTRC", gamma(2.2))]);
    let image = Image::from_u8(2, 1, ColorType::GrayAlpha, vec![0, 7, 128, 200]).unwrap();
    let out = to_srgb(&image, &icc).unwrap();
    let px = out.as_u8().unwrap();
    assert_eq!((px[0], px[1], px[3]), (0, 7, 200));
    assert!(px[2].abs_diff(128) <= 2, "{px:?}");
}

#[test]
fn sixteen_bit_and_errors() {
    let icc = rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve);
    let image = Image::from_u16(1, 1, 16, ColorType::Rgb, vec![1000, 30000, 65535]).unwrap();
    let out = to_srgb(&image, &icc).unwrap();
    for (a, b) in image.as_u16().unwrap().iter().zip(out.as_u16().unwrap()) {
        assert!(a.abs_diff(*b) <= 64, "{a} vs {b}");
    }
    to_srgb(&ramp(), b"not a profile").unwrap_err();
    let gray = Image::from_u8(1, 1, ColorType::Gray, vec![5]).unwrap();
    to_srgb(&gray, &icc).unwrap_err();
}

#[cfg(feature = "png")]
#[test]
fn decode_applies_the_embedded_profile_on_request() {
    use imgalifier::{Decode, Encode, Metadata, embed_metadata};
    let p3 = rgb_profile(
        [0.515_1, 0.241_2, -0.001_1],
        [0.292_0, 0.692_2, 0.041_9],
        [0.157_1, 0.066_6, 0.784_1],
        &srgb_curve,
    );
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![255, 0, 0, 100, 150, 200]).unwrap();
    let png = image.encode(Encode::Png).unwrap();
    let tagged = embed_metadata(
        &png,
        &Metadata {
            icc: Some(p3),
            ..Metadata::default()
        },
    )
    .unwrap();
    assert_eq!(Decode::new(&tagged).run().unwrap(), image);
    let converted = Decode::new(&tagged).to_srgb(true).run().unwrap();
    assert_ne!(converted, image);
    assert_eq!(&converted.as_u8().unwrap()[..3], &[255, 0, 0]);
    assert_eq!(Decode::new(&png).to_srgb(true).run().unwrap(), image);
}

/// A lut16 `A2B0` with XYZ PCS whose 2x2x2 CLUT is the linear map of the sRGB colorants (not compiled yet).
fn lut16_linear_srgb() -> Vec<u8> {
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
    let columns = [SRGB.0, SRGB.1, SRGB.2];
    for corner in 0..8usize {
        let on = [corner >> 2 & 1, corner >> 1 & 1, corner & 1];
        for axis in 0..3 {
            let v: f64 = (0..3).map(|c| on[c] as f64 * columns[c][axis]).sum();
            d.extend_from_slice(&((v * 32768.0).round().min(65535.0) as u16).to_be_bytes());
        }
    }
    ramp(&mut d);
    d
}

#[test]
fn lut16_profile_with_linear_clut_gives_the_srgb_curve() {
    let icc = profile(*b"RGB ", &[(b"A2B0", lut16_linear_srgb())]);
    let image = ramp();
    let out = to_srgb(&image, &icc).unwrap();
    let encode = |v: f64| {
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    let (src, dst) = (image.as_u8().unwrap(), out.as_u8().unwrap());
    for (s, d) in src.as_chunks::<3>().0.iter().zip(dst.as_chunks::<3>().0.iter()) {
        for c in 0..3 {
            let expected = (encode(f64::from(s[c]) / 255.0) * 255.0).round();
            assert!(
                (f64::from(d[c]) - expected).abs() <= 2.0,
                "{s:?} -> {d:?}, channel {c} expected {expected}"
            );
        }
    }
}

#[test]
fn truncated_lookup_table_is_an_error() {
    let mut table = lut16_linear_srgb();
    table.truncate(60);
    let icc = profile(*b"RGB ", &[(b"A2B0", table)]);
    to_srgb(&ramp(), &icc).unwrap_err();
}
