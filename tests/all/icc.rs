//! ICC to sRGB conversion with synthetic matrix/TRC profiles.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image, RenderingIntent, cmyk_to_srgb, cmyk_to_srgb_with, to_srgb};

pub(crate) fn xyz(v: [f64; 3]) -> Vec<u8> {
    let mut d = b"XYZ \0\0\0\0".to_vec();
    for c in v {
        d.extend_from_slice(&((c * 65536.0).round() as i32).to_be_bytes());
    }
    d
}

pub(crate) fn para(g: f64, a: f64, b: f64, c: f64, d: f64) -> Vec<u8> {
    let mut v = b"para\0\0\0\0".to_vec();
    v.extend_from_slice(&[0, 3, 0, 0]);
    for p in [g, a, b, c, d] {
        v.extend_from_slice(&((p * 65536.0).round() as i32).to_be_bytes());
    }
    v
}

pub(crate) fn gamma(g: f64) -> Vec<u8> {
    let mut v = b"curv\0\0\0\0".to_vec();
    v.extend_from_slice(&1u32.to_be_bytes());
    v.extend_from_slice(&((g * 256.0).round() as u16).to_be_bytes());
    v.extend_from_slice(&[0, 0]);
    v
}

pub(crate) fn profile(space: [u8; 4], tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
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

pub(crate) fn srgb_curve() -> Vec<u8> {
    para(2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045)
}

pub(crate) fn rgb_profile(r: [f64; 3], g: [f64; 3], b: [f64; 3], trc: &dyn Fn() -> Vec<u8>) -> Vec<u8> {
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

pub(crate) const SRGB: ([f64; 3], [f64; 3], [f64; 3]) = (
    [0.436_074_7, 0.222_504_5, 0.013_932_2],
    [0.385_064_9, 0.716_878_6, 0.097_104_5],
    [0.143_080_4, 0.060_616_9, 0.714_173_3],
);

pub(crate) fn ramp() -> Image {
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
    use imagia::{Decode, Encode, Metadata, embed_metadata};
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

/// A lut16 `A2B0` with XYZ PCS whose 2x2x2 CLUT is the linear map of the sRGB colorants.
pub(crate) fn lut16_linear_srgb() -> Vec<u8> {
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

/// A lut16 `A2B0` for CMYK with XYZ PCS: the linear RGB `(1-c)(1-k)`, `(1-m)(1-k)`, `(1-y)(1-k)` on a 2x2x2x2 CLUT,
/// which multilinear interpolation reproduces exactly.
pub(crate) fn lut16_cmyk() -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[4, 3, 2, 0]);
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
    ramp(&mut d, 4);
    let columns = <[[f64; 3]; 3]>::from(SRGB);
    for corner in 0..16usize {
        let ink = [corner >> 3 & 1, corner >> 2 & 1, corner >> 1 & 1, corner & 1].map(|b| b as f64);
        let linear = [0, 1, 2].map(|i| (1.0 - ink[i]) * (1.0 - ink[3]));
        for axis in 0..3 {
            let v: f64 = (0..3).map(|c| linear[c] * columns[c][axis]).sum();
            d.extend_from_slice(&((v * 32768.0).round().min(65535.0) as u16).to_be_bytes());
        }
    }
    ramp(&mut d, 3);
    d
}

#[test]
fn cmyk_lookup_table_profile_converts_to_srgb() {
    let icc = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    let inks: [[f64; 4]; 4] = [
        [0.0; 4],
        [0.5, 0.0, 0.0, 0.0],
        [0.2, 0.6, 1.0, 0.0],
        [0.3, 0.3, 0.3, 0.5],
    ];
    let samples: Vec<u16> = inks.iter().flatten().map(|&v| (v * 65535.0).round() as u16).collect();
    let out = cmyk_to_srgb(4, 1, 16, &samples, &icc).unwrap();
    let encode = |v: f64| {
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    let got = out.samples_u16();
    for (p, ink) in inks.iter().enumerate() {
        for c in 0..3 {
            let expected = encode((1.0 - ink[c]) * (1.0 - ink[3])) * 65535.0;
            let value = f64::from(got[p * 3 + c]);
            assert!(
                (value - expected).abs() <= 400.0,
                "pixel {p} channel {c}: {value} vs {expected}"
            );
        }
    }
    assert!(got[..3].iter().all(|&v| v >= 65533));
}

#[test]
fn cmyk_intent_scales_by_the_media_white_and_perceptual_is_the_default() {
    let warm = profile(
        *b"CMYK",
        &[
            (b"wtpt", xyz([0.9642 * 0.9, 0.9, 0.8249 * 0.9])),
            (b"A2B0", lut16_cmyk()),
        ],
    );
    let inks = [0u16; 4];
    let relative = cmyk_to_srgb_with(1, 1, 16, &inks, &warm, RenderingIntent::RelativeColorimetric).unwrap();
    assert!(relative.samples_u16().iter().all(|&v| v >= 65533));
    let absolute = cmyk_to_srgb_with(1, 1, 16, &inks, &warm, RenderingIntent::AbsoluteColorimetric).unwrap();
    assert!(absolute.samples_u16().iter().all(|&v| v < 65000));
    assert_eq!(
        cmyk_to_srgb(1, 1, 16, &inks, &warm).unwrap(),
        cmyk_to_srgb_with(1, 1, 16, &inks, &warm, RenderingIntent::Perceptual).unwrap()
    );
}

#[test]
fn cmyk_conversion_checks_its_arguments() {
    let cmyk = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    cmyk_to_srgb(2, 1, 8, &[0; 4], &cmyk).unwrap_err();
    let rgb = profile(*b"RGB ", &[(b"A2B0", lut16_linear_srgb())]);
    cmyk_to_srgb(1, 1, 8, &[0; 4], &rgb).unwrap_err();
    to_srgb(&ramp(), &cmyk).unwrap_err();
}

#[test]
#[cfg(feature = "jpeg")]
fn decode_to_srgb_applies_the_cmyk_profile_of_a_jpeg() {
    let icc = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    let inks: Vec<u8> = [0, 128, 0, 0].repeat(64);
    let jpeg = imagia::encode_jpeg_cmyk(8, 8, &inks, 95, false).unwrap();
    let meta = imagia::Metadata {
        icc: Some(icc),
        ..Default::default()
    };
    let tagged = imagia::embed_metadata(&jpeg, &meta).unwrap();
    let image = imagia::Decode::new(&tagged).to_srgb(true).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgb);
    let samples = image.samples_u16();
    assert!(samples[0] >= 250 && samples[2] >= 250);
    assert!((180..=196).contains(&samples[1]), "green {}", samples[1]);
}

#[test]
#[cfg(all(feature = "tiff", feature = "metadata"))]
fn decode_to_srgb_applies_the_cmyk_profile_of_a_tiff() {
    const WIDTH: u32 = 2;
    let entries: [(u16, u32); 9] = [
        (256, WIDTH),
        (257, 1),
        (258, 8),
        (259, 1),
        (262, 5),
        (273, 0),
        (277, 4),
        (278, 1),
        (279, 8),
    ];
    let strip: Vec<u8> = [0, 128, 0, 0].repeat(2);
    let strip_at = 8 + 2 + entries.len() * 12 + 4;
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, value) in entries {
        let kind: u16 = if matches!(tag, 256 | 257 | 273 | 278 | 279) {
            4
        } else {
            3
        };
        let value = if tag == 273 { strip_at as u32 } else { value };
        tiff.extend_from_slice(&tag.to_le_bytes());
        tiff.extend_from_slice(&kind.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&value.to_le_bytes());
    }
    tiff.extend_from_slice(&[0; 4]);
    tiff.extend_from_slice(&strip);
    let meta = imagia::Metadata {
        icc: Some(profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())])),
        ..Default::default()
    };
    let tagged = imagia::embed_metadata(&tiff, &meta).unwrap();
    let image = imagia::Decode::new(&tagged).to_srgb(true).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgb);
    let samples = image.samples_u16();
    assert!(samples[0] >= 250 && samples[2] >= 250);
    assert!((180..=196).contains(&samples[1]), "green {}", samples[1]);
}

#[test]
#[cfg(feature = "psd")]
fn decode_to_srgb_applies_the_cmyk_profile_of_a_psd() {
    let icc = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    let mut resource = b"8BIM".to_vec();
    resource.extend_from_slice(&1039u16.to_be_bytes());
    resource.extend_from_slice(&[0, 0]);
    resource.extend_from_slice(&(icc.len() as u32).to_be_bytes());
    resource.extend_from_slice(&icc);
    if icc.len() % 2 == 1 {
        resource.push(0);
    }
    let mut psd = b"8BPS\0\x01\0\0\0\0\0\0\0\x04".to_vec();
    psd.extend_from_slice(&1u32.to_be_bytes());
    psd.extend_from_slice(&2u32.to_be_bytes());
    psd.extend_from_slice(&[0, 8, 0, 4]);
    psd.extend_from_slice(&0u32.to_be_bytes());
    psd.extend_from_slice(&(resource.len() as u32).to_be_bytes());
    psd.extend_from_slice(&resource);
    psd.extend_from_slice(&0u32.to_be_bytes());
    psd.extend_from_slice(&[0, 0]);
    for plane in [[255u8; 2], [127; 2], [255; 2], [255; 2]] {
        psd.extend_from_slice(&plane);
    }
    let image = imagia::Decode::new(&psd).to_srgb(true).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgb);
    let samples = image.samples_u16();
    assert!(samples[0] >= 250 && samples[2] >= 250);
    assert!((180..=196).contains(&samples[1]), "green {}", samples[1]);
}

#[test]
fn colour_space_of_profiles() {
    use imagia::ColourSpace;
    let srgb = rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve);
    assert_eq!(ColourSpace::from_icc(&srgb).unwrap(), ColourSpace::Srgb);
    let p3 = rgb_profile(
        [0.515_1, 0.241_2, -0.001_1],
        [0.292_0, 0.692_2, 0.041_9],
        [0.157_1, 0.066_6, 0.784_1],
        &srgb_curve,
    );
    assert_eq!(ColourSpace::from_icc(&p3).unwrap(), ColourSpace::DisplayP3);
    let odd = rgb_profile([0.9, 0.1, 0.0], SRGB.1, SRGB.2, &srgb_curve);
    assert_eq!(ColourSpace::from_icc(&odd).unwrap(), ColourSpace::OtherRgb);
    let gray = profile(*b"GRAY", &[(b"kTRC", gamma(2.2))]);
    assert_eq!(ColourSpace::from_icc(&gray).unwrap(), ColourSpace::Gray);
    let cmyk = profile(*b"CMYK", &[(b"A2B0", lut16_cmyk())]);
    assert_eq!(ColourSpace::from_icc(&cmyk).unwrap(), ColourSpace::Cmyk);
    ColourSpace::from_icc(b"nonsense").unwrap_err();
}

#[cfg(all(feature = "png", feature = "metadata"))]
#[test]
fn colour_space_of_a_file() {
    use imagia::{ColourSpace, Encode, Metadata, colour_space, embed_metadata};
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![255, 0, 0, 100, 150, 200]).unwrap();
    let png = image.encode(Encode::Png).unwrap();
    assert_eq!(colour_space(&png).unwrap(), ColourSpace::Unspecified);
    let icc = rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve);
    let tagged = embed_metadata(
        &png,
        &Metadata {
            icc: Some(icc),
            ..Metadata::default()
        },
    )
    .unwrap();
    assert_eq!(colour_space(&tagged).unwrap(), ColourSpace::Srgb);
}

/// A one-input lut16 `A2B0` with XYZ PCS mapping a gray value g linearly to g times the D50 white point.
fn lut16_gray_linear() -> Vec<u8> {
    let mut d = b"mft2\0\0\0\0".to_vec();
    d.extend_from_slice(&[1, 3, 2, 0]);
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
    ramp(&mut d, 1);
    for corner in 0..2 {
        for white in [0.9642, 1.0, 0.8249] {
            let v = f64::from(corner) * white;
            d.extend_from_slice(&((v * 32768.0).round().min(65535.0) as u16).to_be_bytes());
        }
    }
    ramp(&mut d, 3);
    d
}

#[test]
fn gray_profile_with_lookup_table_gives_the_srgb_curve() {
    let icc = profile(*b"GRAY", &[(b"A2B0", lut16_gray_linear())]);
    let image = Image::from_u8(3, 1, ColorType::Gray, vec![0, 64, 255]).unwrap();
    let out = to_srgb(&image, &icc).unwrap();
    let pixels = out.as_u8().unwrap();
    assert_eq!(pixels[0], 0);
    assert_eq!(pixels[2], 255);
    let expected = (1.055 * (64.0f64 / 255.0).powf(1.0 / 2.4) - 0.055) * 255.0;
    assert!(
        (f64::from(pixels[1]) - expected).abs() <= 2.0,
        "{} vs {expected}",
        pixels[1]
    );
}

#[cfg(all(feature = "jpeg", feature = "metadata"))]
const ADOBE_RGB: ([f64; 3], [f64; 3], [f64; 3]) = (
    [0.609_74, 0.311_11, 0.019_47],
    [0.205_28, 0.625_67, 0.060_87],
    [0.149_19, 0.063_22, 0.744_57],
);
#[cfg(all(feature = "jpeg", feature = "metadata"))]
const ADOBE_RGB_GAMMA: f64 = 2.199_218_75;
/// XYZ (D50) to linear sRGB, Bruce Lindbloom's matrix.
#[cfg(all(feature = "jpeg", feature = "metadata"))]
const XYZ_D50_TO_SRGB: [[f64; 3]; 3] = [
    [3.133_856_1, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454_0],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

/// What an Adobe RGB triple becomes in sRGB, computed from the matrices alone.
#[cfg(all(feature = "jpeg", feature = "metadata"))]
fn adobe_rgb_to_srgb_reference(rgb: [u8; 3]) -> [u8; 3] {
    let linear = rgb.map(|v| (f64::from(v) / 255.0).powf(ADOBE_RGB_GAMMA));
    let columns = <[[f64; 3]; 3]>::from(ADOBE_RGB);
    let xyz: [f64; 3] = std::array::from_fn(|axis| (0..3).map(|c| columns[c][axis] * linear[c]).sum());
    std::array::from_fn(|c| {
        let lin = (0..3)
            .map(|k| XYZ_D50_TO_SRGB[c][k] * xyz[k])
            .sum::<f64>()
            .clamp(0.0, 1.0);
        let encoded = if lin <= 0.003_130_8 {
            12.92 * lin
        } else {
            1.055 * lin.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    })
}

#[cfg(all(feature = "jpeg", feature = "metadata"))]
#[test]
fn adobe_rgb_jpeg_is_recognised_and_converted_to_srgb() {
    use imagia::{ColourSpace, Decode, Encode, Metadata, Subsampling, colour_space, embed_metadata};
    let icc = rgb_profile(ADOBE_RGB.0, ADOBE_RGB.1, ADOBE_RGB.2, &|| gamma(ADOBE_RGB_GAMMA));
    let patches: [[u8; 3]; 4] = [[200, 100, 50], [30, 160, 90], [90, 90, 220], [128, 128, 128]];
    for subsampling in [Subsampling::S444, Subsampling::S420] {
        let mut pixels = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                pixels.extend_from_slice(&patches[usize::from(y >= 16) * 2 + usize::from(x >= 16)]);
            }
        }
        let image = Image::from_u8(32, 32, ColorType::Rgb, pixels).unwrap();
        let jpeg = image
            .encode(Encode::Jpeg {
                quality: 100,
                subsampling,
            })
            .unwrap();
        let tagged = embed_metadata(
            &jpeg,
            &Metadata {
                icc: Some(icc.clone()),
                ..Metadata::default()
            },
        )
        .unwrap();
        assert_eq!(colour_space(&tagged).unwrap(), ColourSpace::AdobeRgb);
        let untouched = Decode::new(&tagged).run().unwrap();
        let converted = Decode::new(&tagged).to_srgb(true).run().unwrap();
        assert_ne!(converted, untouched);
        for (patch, (px, py)) in patches.iter().zip([(8, 8), (24, 8), (8, 24), (24, 24)]) {
            let at = (py * 32 + px) * 3;
            let want = adobe_rgb_to_srgb_reference(*patch);
            let got = &converted.as_u8().unwrap()[at..at + 3];
            for (g, w) in got.iter().zip(want) {
                assert!(g.abs_diff(w) <= 4, "{subsampling:?} {patch:?}: {got:?} vs {want:?}");
            }
        }
    }
}
