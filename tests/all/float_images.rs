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

use imagia::{ColorType, Decode, EncodeFloat, FloatImage, decode_float};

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

#[test]
fn exr_encoder_compressions() {
    use imagia::ExrCompression::{None, Piz, Pxr24, Rle, Zip, Zips};
    let (w, h) = (37usize, 41usize);
    let samples: Vec<f32> = (0..w * h * 4)
        .map(|i| match (i / 4) % 11 {
            0..=4 => 0.5,
            _ => ((i * 7919) % 1000) as f32 * 0.0137 - 3.0,
        })
        .collect();
    let image = FloatImage::new(w as u32, h as u32, ColorType::Rgba, samples).unwrap();
    for half in [false, true] {
        let reference = decode_float(&image.encode(EncodeFloat::Exr { half }).unwrap()).unwrap();
        for compression in [None, Rle, Zips, Zip, Piz, Pxr24] {
            let bytes = image.encode(EncodeFloat::ExrWith { half, compression }).unwrap();
            let back = decode_float(&bytes).unwrap();
            if compression == Pxr24 && !half {
                for (a, b) in back.data().iter().zip(reference.data()) {
                    assert!((a - b).abs() <= b.abs() / 32768.0 + 1e-30, "{a} vs {b}");
                }
            } else {
                assert_eq!(back, reference, "{compression:?} half={half}");
            }
            let path = format!("tmp/test_out/exr_enc_{compression:?}_{half}.exr");
            let plain = format!("tmp/test_out/exr_enc_plain_{half}.exr");
            if crate::external::command("oiiotool").arg("--version").output().is_ok() {
                std::fs::create_dir_all("tmp/test_out").unwrap();
                std::fs::write(&path, &bytes).unwrap();
                std::fs::write(&plain, image.encode(EncodeFloat::Exr { half }).unwrap()).unwrap();
                let tolerance = if compression == Pxr24 && !half { "0.001" } else { "0" };
                let status = crate::external::command("oiiotool")
                    .args([&path, &plain, "--fail", tolerance, "--diff"])
                    .status()
                    .unwrap();
                assert!(status.success(), "oiiotool reads {path} differently");
            }
        }
    }
}

#[test]
fn exr_piz_encoder_shapes() {
    use imagia::ExrCompression::{None, Piz};
    for (w, h) in [(1usize, 1usize), (1, 40), (40, 1), (2, 3), (63, 70), (130, 65)] {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb] {
            let n = w * h * color.channels();
            let samples: Vec<f32> = (0..n)
                .map(|i| ((i / color.channels()) as f32 * 0.01).sin() * 4.0 + (i % color.channels()) as f32)
                .collect();
            let image = FloatImage::new(w as u32, h as u32, color, samples).unwrap();
            for half in [false, true] {
                let plain = image
                    .encode(EncodeFloat::ExrWith {
                        half,
                        compression: None,
                    })
                    .unwrap();
                let piz = image.encode(EncodeFloat::ExrWith { half, compression: Piz }).unwrap();
                assert_eq!(
                    decode_float(&piz).unwrap(),
                    decode_float(&plain).unwrap(),
                    "{w}x{h} {color:?} {half}"
                );
                if w * h > 1000 {
                    assert!(
                        piz.len() < plain.len(),
                        "{w}x{h} {color:?} {half}: {} vs {}",
                        piz.len(),
                        plain.len()
                    );
                }
            }
        }
    }
}

#[test]
fn exr_b44_encoder_is_read_like_oiiotool() {
    use imagia::ExrCompression::{B44, None};
    for (w, h) in [(37usize, 21usize), (64, 64), (5, 3)] {
        let samples: Vec<f32> = (0..w * h * 3)
            .map(|i| {
                let (p, c) = (i / 3, i % 3);
                let (x, y) = ((p % w) as f32, (p / w) as f32);
                (x * 0.11 + y * 0.07 + c as f32).sin() * 2.0 + 3.5
            })
            .collect();
        let image = FloatImage::new(w as u32, h as u32, ColorType::Rgb, samples.clone()).unwrap();
        let bytes = image
            .encode(EncodeFloat::ExrWith {
                half: true,
                compression: B44,
            })
            .unwrap();
        let plain = image
            .encode(EncodeFloat::ExrWith {
                half: true,
                compression: None,
            })
            .unwrap();
        let back = decode_float(&bytes).unwrap();
        let worst = back
            .data()
            .iter()
            .zip(&samples)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 0.2, "{w}x{h}: worst error {worst}");
        assert!(
            bytes.len() < plain.len() || w * h < 100,
            "{w}x{h}: {} vs {}",
            bytes.len(),
            plain.len()
        );
        if crate::external::command("oiiotool").arg("--version").output().is_ok() {
            std::fs::create_dir_all("tmp/test_out").unwrap();
            let (path, reference) = (
                format!("tmp/test_out/b44_{w}x{h}.exr"),
                format!("tmp/test_out/b44_{w}x{h}_ref.exr"),
            );
            std::fs::write(&path, &bytes).unwrap();
            let status = crate::external::command("oiiotool")
                .args([&path, "-d", "half", "--compression", "none", "-o", &reference])
                .status()
                .unwrap();
            assert!(status.success(), "oiiotool rejects the B44 file");
            assert_eq!(
                decode_float(&std::fs::read(&reference).unwrap()).unwrap(),
                back,
                "{w}x{h}"
            );
        }
    }
}

#[test]
fn exr_b44a_stores_flat_blocks_in_three_bytes() {
    use imagia::ExrCompression::{B44, B44A};
    let (w, h) = (32usize, 32usize);
    let mut samples = vec![0.5f32; w * h];
    for (i, v) in samples.iter_mut().enumerate().filter(|(i, _)| i % w >= 24) {
        *v = 1.0 + (i % 7) as f32 * 0.25;
    }
    let image = FloatImage::new(w as u32, h as u32, ColorType::Gray, samples.clone()).unwrap();
    let encode = |compression| {
        image
            .encode(EncodeFloat::ExrWith {
                half: true,
                compression,
            })
            .unwrap()
    };
    let (plain, flat) = (encode(B44), encode(B44A));
    assert!(flat.len() < plain.len(), "{} vs {}", flat.len(), plain.len());
    assert_eq!(decode_float(&flat).unwrap(), decode_float(&plain).unwrap());
}

#[test]
fn exr_tiled_encoder_matches_the_scanline_encoder() {
    use imagia::ExrCompression::{None, Piz, Rle, Zip, Zips};
    for (w, h) in [(1usize, 1usize), (37, 41), (64, 64), (130, 17)] {
        let samples: Vec<f32> = (0..w * h * 3)
            .map(|i| ((i * 7919) % 1000) as f32 * 0.0137 - 3.0)
            .collect();
        let image = FloatImage::new(w as u32, h as u32, ColorType::Rgb, samples).unwrap();
        for half in [false, true] {
            let reference = decode_float(&image.encode(EncodeFloat::Exr { half }).unwrap()).unwrap();
            for compression in [None, Rle, Zips, Zip, Piz] {
                for tile in [16u16, 32] {
                    let bytes = image
                        .encode(EncodeFloat::ExrTiled {
                            half,
                            compression,
                            tile,
                        })
                        .unwrap();
                    assert_eq!(bytes[5] & 2, 2, "tiled flag");
                    assert_eq!(
                        decode_float(&bytes).unwrap(),
                        reference,
                        "{w}x{h} {compression:?} half={half} tile={tile}"
                    );
                }
            }
        }
    }
}

#[test]
fn bc6h_encoder_round_trips_hdr_gradients() {
    use imagia::{ColorType, EncodeFloat, FloatImage};
    let (w, h) = (22u32, 13u32);
    let data: Vec<f32> = (0..(w * h) as usize)
        .flat_map(|i| {
            // colours on one line within one octave per channel: mode 10 has one pair of endpoints per block and
            // interpolates the half-float bit patterns, which is only close to linear inside an octave
            let t = (i as u32 % w) as f32 * 0.07 + (i as u32 / w) as f32 * 0.05;
            [2.0 + t, 4.0 + t * 1.5, 7.9 - t * 0.3]
        })
        .collect();
    let image = FloatImage::new(w, h, ColorType::Rgb, data.clone()).unwrap();
    let file = image.encode(EncodeFloat::DdsBc6h).unwrap();
    assert_eq!(&file[84..88], b"DX10");
    let back = imagia::decode_float(&file).unwrap();
    assert_eq!((back.width(), back.height()), (w, h));
    let worst = back
        .data()
        .iter()
        .zip(&data)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(worst < 0.3, "worst absolute error {worst}");
}

#[test]
fn bc6h_encoder_handles_two_region_blocks() {
    use imagia::{ColorType, EncodeFloat, FloatImage};
    let (w, h) = (16u32, 8u32);
    let data: Vec<f32> = (0..(w * h) as usize)
        .flat_map(|i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let t = (x % 4) as f32 * 0.1 + y as f32 * 0.02;
            if (x / 2) % 2 == 0 {
                [0.5 + t, 0.2 + t, 0.1]
            } else {
                [40.0 + t, 90.0, 300.0 - t * 5.0]
            }
        })
        .collect();
    let image = FloatImage::new(w, h, ColorType::Rgb, data.clone()).unwrap();
    let file = image.encode(EncodeFloat::DdsBc6h).unwrap();
    let dir = std::path::Path::new("tmp/test_out/bc6h");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("two_regions.dds"), &file).unwrap();
    let back = imagia::decode_float(&file).unwrap();
    let worst = back
        .data()
        .iter()
        .zip(&data)
        .map(|(a, b)| (a - b).abs() / b.abs().max(1.0))
        .fold(0.0f32, f32::max);
    assert!(worst < 0.15, "worst relative error {worst}");
}

#[test]
fn signed_bc6h_encoder_keeps_negative_samples() {
    use imagia::{ColorType, EncodeFloat, FloatImage};
    let (w, h) = (16u32, 8u32);
    let data: Vec<f32> = (0..(w * h) as usize)
        .flat_map(|i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let t = (x % 4) as f32 * 0.05 + y as f32 * 0.02;
            if (x / 2) % 2 == 0 {
                [-2.0 + t, 1.0 + t, -0.5]
            } else {
                [3.0 - t, -4.0, 2.0 + t]
            }
        })
        .collect();
    let image = FloatImage::new(w, h, ColorType::Rgb, data.clone()).unwrap();
    let file = image.encode(EncodeFloat::DdsBc6hSigned).unwrap();
    assert_eq!(u32::from_le_bytes(file[128..132].try_into().unwrap()), 96);
    let dir = std::path::Path::new("tmp/test_out/bc6h");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("signed.dds"), &file).unwrap();
    let back = imagia::decode_float(&file).unwrap();
    assert_eq!((back.width(), back.height()), (w, h));
    let worst = back
        .data()
        .iter()
        .zip(&data)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(worst < 0.5, "worst absolute error {worst}");
}

#[cfg(feature = "jxl")]
#[test]
fn jxl_decodes_to_float_close_to_the_integer_samples() {
    use imagia::{ColorType, Decode, Encode, Image};
    let data: Vec<u8> = (0..16 * 9 * 3).map(|i| (i * 5) as u8).collect();
    let image = Image::from_u8(16, 9, ColorType::Rgb, data.clone()).unwrap();
    let bytes = image.encode(Encode::Jxl).unwrap();
    let float = Decode::new(&bytes).run_float().unwrap();
    assert_eq!((float.width(), float.height(), float.color()), (16, 9, ColorType::Rgb));
    for (f, &v) in float.data().iter().zip(&data) {
        assert!((f - f32::from(v) / 255.0).abs() < 1.0 / 255.0, "{f} vs {v}");
    }
}

fn float_rgba(pixels: &[[f32; 4]]) -> FloatImage {
    FloatImage::new(pixels.len() as u32, 1, ColorType::Rgba, pixels.concat()).unwrap()
}

#[test]
fn float_adjustments_keep_alpha_and_do_not_clamp() {
    let image = float_rgba(&[[0.25, 0.5, 2.0, 0.5], [0.0, 1.0, 0.5, 1.0]]);
    assert_eq!(
        image.invert().unwrap().data(),
        &[0.75, 0.5, -1.0, 0.5, 1.0, 0.0, 0.5, 1.0]
    );
    assert_eq!(image.gamma(1.0).unwrap().data(), image.data());
    assert!((image.gamma(2.0).unwrap().data()[0] - 0.5).abs() < 1e-6);
    image.gamma(0.0).unwrap_err();
    let bc = image.brightness_contrast(0.1, 2.0).unwrap();
    assert!((bc.data()[0] - 0.1).abs() < 1e-6 && (bc.data()[2] - 3.6).abs() < 1e-5);
    assert_eq!(bc.data()[3], 0.5);
    let gray = image.saturate(0.0).unwrap();
    assert!(gray.data()[..3].windows(2).all(|w| (w[0] - w[1]).abs() < 1e-6));
    assert_eq!(image.saturate(1.0).unwrap().data(), image.data());
}

#[test]
fn float_premultiply_round_trips_and_sharpen_keeps_flat() {
    let image = float_rgba(&[[0.5, 1.0, 2.0, 0.5], [0.3, 0.3, 0.3, 0.0]]);
    let pre = image.premultiply_alpha().unwrap();
    assert_eq!(&pre.data()[..4], &[0.25, 0.5, 1.0, 0.5]);
    assert_eq!(&image.unpremultiply_alpha().unwrap().data()[4..7], &[0.0, 0.0, 0.0]);
    assert_eq!(&pre.unpremultiply_alpha().unwrap().data()[..4], &image.data()[..4]);
    let flat = FloatImage::new(8, 8, ColorType::Gray, vec![0.4; 64]).unwrap();
    assert!(
        flat.sharpen(1.0, 2.0)
            .unwrap()
            .data()
            .iter()
            .all(|v| (v - 0.4).abs() < 1e-5)
    );
}

#[test]
fn float_pad_flatten_histogram_median_sobel() {
    let rgba = FloatImage::new(2, 1, ColorType::Rgba, vec![1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, 1.0]).unwrap();

    let padded = rgba.pad(1, 2, 0, 1, &[0.0, 0.0, 0.0, 1.0]).unwrap();
    assert_eq!((padded.width(), padded.height()), (3, 4));
    assert_eq!(&padded.data()[(2 * 3 + 1) * 4..(2 * 3 + 2) * 4], &[1.0, 0.0, 0.0, 0.5]);
    assert_eq!(&padded.data()[..4], &[0.0, 0.0, 0.0, 1.0]);
    rgba.pad(1, 0, 0, 0, &[0.0]).unwrap_err();

    let flat = rgba.flatten(&[0.0, 0.0, 1.0]).unwrap();
    assert_eq!(flat.color(), ColorType::Rgb);
    assert_eq!(&flat.data()[..3], &[0.5, 0.0, 0.5]);
    assert_eq!(&flat.data()[3..], &[0.0, 1.0, 0.0]);

    let histogram = rgba.histogram(2).unwrap();
    assert_eq!(histogram.len(), 3);
    assert_eq!(histogram[0], vec![1, 1]);
    assert_eq!(histogram[1], vec![1, 1]);

    let gray = FloatImage::new(3, 3, ColorType::Gray, vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
    assert!(gray.median(1).unwrap().data().iter().all(|&v| v == 0.0));
    assert_eq!(gray.median(0).unwrap().data(), gray.data());

    let edge = FloatImage::new(3, 1, ColorType::Gray, vec![0.0, 0.0, 1.0]).unwrap();
    let sobel = edge.sobel().unwrap();
    assert_eq!(sobel.data()[0], 0.0);
    assert!(sobel.data()[1] > 0.0 && sobel.data()[2] > 0.0);
}
