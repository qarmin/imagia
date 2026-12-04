//! Floating point decoding and encoding (`FloatImage`).
#![cfg(all(
    feature = "exr",
    feature = "pnm",
    feature = "fits",
    feature = "hdr",
    feature = "tiff",
    feature = "dds"
))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use imgalifier::{ColorType, Decode, EncodeFloat, FloatImage, decode_float};

fn read(rel: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(rel)).unwrap()
}

fn channel(image: &FloatImage, c: usize) -> Vec<f32> {
    image.data().iter().skip(c).step_by(image.channels()).copied().collect()
}

#[test]
fn every_reader_returns_the_same_floats() {
    let exr = decode_float(&read("exr/half-rgba-zip.exr")).unwrap();
    assert_eq!((exr.width(), exr.height(), exr.color()), (83, 45, ColorType::Rgba));
    assert!(exr.data().iter().any(|&v| v > 1.0), "the fixture needs HDR values");
    let rgb: Vec<f32> = exr
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();

    let pfm = decode_float(&read("float/rgb.pfm")).unwrap();
    assert_eq!(pfm.data(), &rgb[..], "PFM");
    let tiff = decode_float(&read("float/rgb.tif")).unwrap();
    assert_eq!(tiff.data(), &rgb[..], "TIFF RGB");
    let rgba = decode_float(&read("float/rgba.tif")).unwrap();
    assert_eq!((rgba.color(), rgba.data()), (ColorType::Rgba, exr.data()), "TIFF RGBA");
    let fits = decode_float(&read("float/gray.fits")).unwrap();
    assert_eq!(
        (fits.color(), fits.data()),
        (ColorType::Gray, &channel(&exr, 0)[..]),
        "FITS"
    );
}

#[test]
fn integer_decoding_of_float_files_is_the_clamped_float_image() {
    for file in [
        "exr/half-rgba-zip.exr",
        "float/rgb.pfm",
        "float/rgb.tif",
        "float/gray.fits",
    ] {
        let bytes = read(file);
        let float = decode_float(&bytes).unwrap();
        assert_eq!(
            Decode::new(&bytes).run().unwrap(),
            float.to_image(16).unwrap(),
            "{file}"
        );
    }
}

#[test]
fn float_encoders_round_trip() {
    let samples: Vec<f32> = (0..7 * 5 * 3).map(|i| (i as f32 - 20.0) * 0.173).collect();
    let image = FloatImage::new(7, 5, ColorType::Rgb, samples.clone()).unwrap();
    for how in [
        EncodeFloat::Exr { half: false },
        EncodeFloat::Pfm,
        EncodeFloat::Fits,
        EncodeFloat::Tiff,
    ] {
        let back = decode_float(&image.encode(how).unwrap()).unwrap();
        assert_eq!(back, image, "{how:?}");
    }
    let half = decode_float(&image.encode(EncodeFloat::Exr { half: true }).unwrap()).unwrap();
    for (a, b) in half.data().iter().zip(&samples) {
        assert!((a - b).abs() <= b.abs() / 1024.0 + 1e-7, "{a} vs {b}");
    }
    let hdr = decode_float(&image.encode(EncodeFloat::Hdr).unwrap()).unwrap();
    assert_eq!(hdr.color(), ColorType::Rgb);
    for (a, b) in hdr.data().iter().zip(&samples) {
        let expected = b.max(0.0);
        assert!(
            (a - expected).abs() <= expected.max(0.5) / 100.0 + 0.05,
            "{a} vs {expected}"
        );
    }
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgba] {
        let n = 6 * 4 * color.channels();
        let img = FloatImage::new(6, 4, color, (0..n).map(|i| i as f32 * 0.37 - 3.0).collect()).unwrap();
        for how in [EncodeFloat::Exr { half: false }, EncodeFloat::Tiff] {
            assert_eq!(
                decode_float(&img.encode(how).unwrap()).unwrap(),
                img,
                "{how:?} {color:?}"
            );
        }
    }
}

#[test]
fn integer_images_become_floats_and_back() {
    let png = read("../corpus/png/src00-61x37-rgb.png");
    let image = Decode::new(&png).run().unwrap();
    let float = decode_float(&png).unwrap();
    assert_eq!(float, FloatImage::from_image(&image));
    assert_eq!(float.to_image(8).unwrap(), image);
}

#[test]
fn bc6h_keeps_its_range() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if !(name.starts_with("bc6h") && name.ends_with(".dds")) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let float = decode_float(&bytes).unwrap();
        assert_eq!(float.color(), ColorType::Rgb, "{name}");
        let (a, b) = (
            Decode::new(&bytes).run().unwrap().samples_u16(),
            float.to_image(16).unwrap().samples_u16(),
        );
        assert!(a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= 1), "{name}");
        assert!(
            float.data().iter().any(|&v| !(0.0..=1.0).contains(&v)),
            "{name}: nothing outside 0..1"
        );
        seen += 1;
    }
    assert!(seen >= 2);
}
