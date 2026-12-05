#![cfg(feature = "all")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use imgalifier::dicom::{FrameShape, TransferSyntax, decode_frame, encode_frame};
use imgalifier::{ColorType, Decode, Encode, Error, Format, Image, Limits, Scale};
use proptest::prelude::*;

fn noise(len: usize, max: u16, seed: u32) -> Vec<u16> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % (u32::from(max) + 1)) as u16
        })
        .collect()
}

/// Smooth gradient plus a little noise, closer to a photograph than pure noise.
fn photo(width: u32, height: u32, bits: u8, color: ColorType, seed: u32) -> Image {
    let max = imgalifier::max_value(bits);
    let c = color.channels();
    let n = noise(width as usize * height as usize * c, 7, seed);
    let mut samples = Vec::with_capacity(n.len());
    for y in 0..height {
        for x in 0..width {
            for k in 0..c {
                let base = (u64::from(x + y + k as u32 * 17) * u64::from(max) / u64::from(width + height + 40)) as u16;
                samples.push(base.saturating_add(n[samples.len()]).min(max));
            }
        }
    }
    Image::from_samples(width, height, bits, color, samples).unwrap()
}

const LOSSLESS: [Encode; 8] = [
    Encode::JpegLossless { predictor: 1 },
    Encode::JpegLossless { predictor: 7 },
    Encode::JpegLs,
    Encode::Jpeg2000 {
        resolutions: 6,
        codeblock: 64,
    },
    Encode::Htj2k {
        decompositions: 5,
        rpcl: true,
    },
    Encode::Jxl,
    Encode::Png,
    Encode::Tiff,
];

fn supports(how: Encode, image: &Image) -> bool {
    match how {
        Encode::JpegLossless { .. } | Encode::Jpeg2000 { .. } | Encode::Htj2k { .. } => {
            matches!(image.color(), ColorType::Gray | ColorType::Rgb) && image.bits() >= 2
        }
        Encode::JpegLs => image.bits() >= 2,
        Encode::Tiff => image.color() != ColorType::GrayAlpha && matches!(image.bits(), 8 | 16),
        Encode::Png => matches!(image.bits(), 8 | 16),
        Encode::Jxl => matches!(image.bits(), 8 | 16),
        _ => true,
    }
}

#[test]
fn lossless_round_trips_on_photo_like_images() {
    for (bits, color) in [
        (8, ColorType::Gray),
        (12, ColorType::Gray),
        (16, ColorType::Gray),
        (8, ColorType::Rgb),
        (16, ColorType::Rgb),
        (8, ColorType::Rgba),
    ] {
        let image = photo(67, 45, bits, color, u32::from(bits) * 31);
        for how in LOSSLESS.iter().filter(|h| supports(**h, &image)) {
            let bytes = image
                .encode(*how)
                .unwrap_or_else(|e| panic!("{how:?} {bits}-bit {color:?}: {e}"));
            assert_eq!(Format::detect(&bytes), Some(how.format()), "{how:?}");
            let back = imgalifier::decode(&bytes).unwrap_or_else(|e| panic!("{how:?} {bits}-bit {color:?}: {e}"));
            let back = if matches!(how, Encode::Png | Encode::Jxl | Encode::Tiff) && back.bits() != image.bits() {
                Image::from_samples(
                    back.width(),
                    back.height(),
                    image.bits(),
                    back.color(),
                    back.samples_u16(),
                )
                .unwrap()
            } else {
                back
            };
            assert_eq!(back, image, "{how:?} {bits}-bit {color:?}");
        }
    }
}

#[test]
fn rle_round_trips_through_dicom_frames() {
    for (bits, color) in [(8, ColorType::Gray), (12, ColorType::Gray), (16, ColorType::Rgb)] {
        let image = photo(33, 21, bits, color, 5);
        let shape = FrameShape {
            width: 33,
            height: 21,
            bits_stored: bits,
            color,
        };
        for ts in [
            TransferSyntax::RleLossless,
            TransferSyntax::JpegLsLossless,
            TransferSyntax::JpegLosslessSv1,
            TransferSyntax::Htj2kLosslessRpcl,
            TransferSyntax::ExplicitVrLittleEndian,
        ] {
            let frame = encode_frame(ts, &image).unwrap();
            assert!(
                !ts.is_encapsulated() || frame.len().is_multiple_of(2),
                "{ts:?} fragment length"
            );
            assert_eq!(decode_frame(ts, &frame, shape).unwrap(), image, "{ts:?}");
        }
    }
}

#[test]
fn optimized_huffman_jpeg_is_smaller_with_identical_pixels() {
    use imgalifier::Subsampling;
    for (color, subsampling) in [
        (ColorType::Rgb, Subsampling::S420),
        (ColorType::Rgb, Subsampling::S444),
        (ColorType::Gray, Subsampling::S420),
    ] {
        let image = photo(67, 43, 8, color, 5);
        let plain = image
            .encode(Encode::Jpeg {
                quality: 80,
                subsampling,
            })
            .unwrap();
        let optimized = image
            .encode(Encode::JpegOptimized {
                quality: 80,
                subsampling,
            })
            .unwrap();
        assert!(optimized.len() < plain.len());
        let (a, b) = (
            Decode::new(&plain).run().unwrap(),
            Decode::new(&optimized).run().unwrap(),
        );
        assert_eq!(a.samples_u16(), b.samples_u16());
    }
}

#[test]
fn progressive_jpeg_has_identical_pixels_and_libjpeg_reads_it() {
    use imgalifier::Subsampling;
    for (w, h, color, subsampling) in [
        (67, 43, ColorType::Rgb, Subsampling::S420),
        (64, 64, ColorType::Rgb, Subsampling::S444),
        (35, 90, ColorType::Rgb, Subsampling::S422),
        (50, 31, ColorType::Gray, Subsampling::S420),
        (1, 1, ColorType::Gray, Subsampling::S420),
        (300, 200, ColorType::Rgb, Subsampling::S420),
    ] {
        let image = photo(w, h, 8, color, 7);
        let quality = 85;
        let plain = image.encode(Encode::Jpeg { quality, subsampling }).unwrap();
        let progressive = image.encode(Encode::JpegProgressive { quality, subsampling }).unwrap();
        assert!(progressive.windows(2).any(|m| m == [0xFF, 0xC2]));
        assert!(w * h < 10_000 || progressive.len() < plain.len());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
        std::fs::create_dir_all(&dir).unwrap();
        let (pa, pb) = (dir.join("prog_a.jpg"), dir.join("prog_b.jpg"));
        std::fs::write(&pa, &plain).unwrap();
        std::fs::write(&pb, &progressive).unwrap();
        let djpeg = |path: &std::path::Path| std::process::Command::new("djpeg").arg(path).output();
        if let (Ok(x), Ok(y)) = (djpeg(&pa), djpeg(&pb)) {
            assert!(x.status.success() && y.status.success(), "djpeg failed on {w}x{h}");
            assert_eq!(x.stdout, y.stdout, "libjpeg decodes {w}x{h} differently");
        }
        let (a, b) = (
            Decode::new(&plain).run().unwrap(),
            Decode::new(&progressive).run().unwrap(),
        );
        assert_eq!(a.samples_u16(), b.samples_u16(), "{w}x{h} {color:?} {subsampling:?}");
    }
}

#[test]
fn progressive_jpeg_is_byte_identical_to_cjpeg() {
    use imgalifier::Subsampling;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if std::process::Command::new("cjpeg").arg("-version").output().is_err() {
        return;
    }
    for name in [
        "src00-61x37-ppm-binary.ppm",
        "src00-64x48-ppm-binary.ppm",
        "src00-61x37-pgm-binary.pgm",
    ] {
        let path = root.join("tests/corpus/pnm").join(name);
        let image = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
        let gray = image.color() == ColorType::Gray;
        for (subsampling, sample) in [
            (Subsampling::S420, "2x2"),
            (Subsampling::S422, "2x1"),
            (Subsampling::S444, "1x1"),
        ] {
            if gray && subsampling != Subsampling::S420 {
                continue;
            }
            for quality in [40u8, 75, 98] {
                let ours = image.encode(Encode::JpegProgressive { quality, subsampling }).unwrap();
                let theirs = std::process::Command::new("cjpeg")
                    .args([
                        "-progressive",
                        "-dct",
                        "int",
                        "-quality",
                        &quality.to_string(),
                        "-sample",
                    ])
                    .arg(if gray { "1x1" } else { sample })
                    .arg(&path)
                    .output()
                    .unwrap()
                    .stdout;
                assert!(ours == theirs, "{name} {sample} q{quality}: differs from cjpeg");
            }
        }
    }
}

#[test]
fn arithmetic_progressive_jpeg_is_byte_identical_to_cjpeg() {
    use imgalifier::Subsampling;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if std::process::Command::new("cjpeg").arg("-version").output().is_err() {
        return;
    }
    for name in [
        "src00-61x37-ppm-binary.ppm",
        "src00-64x48-ppm-binary.ppm",
        "src00-61x37-pgm-binary.pgm",
    ] {
        let path = root.join("tests/corpus/pnm").join(name);
        let image = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
        let gray = image.color() == ColorType::Gray;
        for (subsampling, sample) in [
            (Subsampling::S420, "2x2"),
            (Subsampling::S422, "2x1"),
            (Subsampling::S444, "1x1"),
        ] {
            if gray && subsampling != Subsampling::S420 {
                continue;
            }
            for quality in [40u8, 75, 98] {
                let ours = image
                    .encode(Encode::JpegArithmeticProgressive { quality, subsampling })
                    .unwrap();
                let theirs = std::process::Command::new("cjpeg")
                    .args([
                        "-progressive",
                        "-arithmetic",
                        "-dct",
                        "int",
                        "-quality",
                        &quality.to_string(),
                        "-sample",
                    ])
                    .arg(if gray { "1x1" } else { sample })
                    .arg(&path)
                    .output()
                    .unwrap()
                    .stdout;
                assert!(ours == theirs, "{name} {sample} q{quality}: differs from cjpeg");
            }
        }
    }
}

#[test]
fn arithmetic_jpeg_is_byte_identical_to_cjpeg_and_decodes_like_huffman() {
    use imgalifier::Subsampling;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let have_cjpeg = std::process::Command::new("cjpeg").arg("-version").output().is_ok();
    for name in [
        "src00-61x37-ppm-binary.ppm",
        "src00-64x48-ppm-binary.ppm",
        "src00-61x37-pgm-binary.pgm",
    ] {
        let path = root.join("tests/corpus/pnm").join(name);
        let image = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
        let gray = image.color() == ColorType::Gray;
        for (subsampling, sample) in [
            (Subsampling::S420, "2x2"),
            (Subsampling::S422, "2x1"),
            (Subsampling::S444, "1x1"),
        ] {
            if gray && subsampling != Subsampling::S420 {
                continue;
            }
            for quality in [40u8, 90] {
                let ours = image.encode(Encode::JpegArithmetic { quality, subsampling }).unwrap();
                let huffman = image.encode(Encode::Jpeg { quality, subsampling }).unwrap();
                assert!(ours.len() < huffman.len(), "{name} {sample} q{quality}");
                let (a, b) = (
                    Decode::new(&ours).run().unwrap().samples_u16(),
                    Decode::new(&huffman).run().unwrap().samples_u16(),
                );
                let worst = a.iter().zip(&b).map(|(&x, &y)| x.abs_diff(y)).max().unwrap();
                assert!(worst <= 3, "{name} {sample} q{quality}: decoders differ by {worst}");
                if have_cjpeg {
                    let theirs = std::process::Command::new("cjpeg")
                        .args([
                            "-arithmetic",
                            "-dct",
                            "int",
                            "-quality",
                            &quality.to_string(),
                            "-sample",
                            if gray { "1x1" } else { sample },
                        ])
                        .arg(&path)
                        .output()
                        .unwrap()
                        .stdout;
                    assert!(ours == theirs, "{name} {sample} q{quality}: differs from cjpeg");
                }
            }
        }
    }
}

#[test]
fn jpeg_lossy_round_trip_is_close_and_scales_in_the_dct() {
    let image = photo(1003, 517, 8, ColorType::Rgb, 9);
    let jpeg = image.to_jpeg(95).unwrap();
    assert_eq!(Format::detect(&jpeg), Some(Format::Jpeg));
    let back = imgalifier::decode(&jpeg).unwrap();
    assert_eq!((back.width(), back.height(), back.color()), (1003, 517, ColorType::Rgb));
    let a = image.samples_u16();
    let b = back.samples_u16();
    let mse: f64 = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    assert!(10.0 * (65025.0 / mse).log10() > 35.0, "PSNR too low, mse {mse}");
    for (scale, w, h) in [
        (Scale::Half, 502, 259),
        (Scale::Quarter, 251, 130),
        (Scale::Eighth, 126, 65),
    ] {
        let small = imgalifier::decode_scaled(&jpeg, scale).unwrap();
        assert_eq!((small.width(), small.height()), (w, h), "{scale:?}");
    }
}

#[test]
fn other_formats_scale_by_averaging() {
    let image = photo(100, 50, 12, ColorType::Gray, 3);
    let bytes = image.encode(Encode::JpegLs).unwrap();
    let small = imgalifier::decode_scaled(&bytes, Scale::Quarter).unwrap();
    assert_eq!((small.width(), small.height(), small.bits()), (25, 13, 12));
}

#[test]
fn thumbnails_from_lossy_lossless_and_16_bit() {
    let rgb = photo(2000, 1200, 8, ColorType::Rgb, 1);
    let deep = photo(1800, 1300, 12, ColorType::Gray, 2);
    for input in [
        rgb.to_jpeg(90).unwrap(),
        rgb.encode(Encode::JPEG_LOSSLESS_SV1).unwrap(),
        deep.encode(Encode::JPEG_LOSSLESS_SV1).unwrap(),
        deep.encode(Encode::JpegLs).unwrap(),
    ] {
        let thumb = imgalifier::thumbnail(&input, 512, 90).unwrap();
        let t = imgalifier::decode(&thumb).unwrap();
        assert!(
            t.width() >= 512 && t.height() >= 512 && t.width() <= 1000,
            "{}x{}",
            t.width(),
            t.height()
        );
        assert_eq!(t.bits(), 8);
    }
}

#[test]
fn limits_refuse_before_decoding() {
    let image = photo(300, 200, 8, ColorType::Gray, 4);
    let bytes = image.encode(Encode::JpegLs).unwrap();
    let tight = Limits {
        max_pixels: 1000,
        ..Limits::default()
    };
    assert!(matches!(
        Decode::new(&bytes).limits(tight).run(),
        Err(Error::LimitExceeded { .. })
    ));
}

#[test]
fn garbage_is_an_error_not_a_panic() {
    let image = photo(64, 64, 8, ColorType::Rgb, 6);
    for how in [
        Encode::JPEG_DEFAULT,
        Encode::JpegLs,
        Encode::JPEG2000_DEFAULT,
        Encode::HTJ2K_DEFAULT,
        Encode::Jxl,
        Encode::Png,
        Encode::JPEG_LOSSLESS_SV1,
    ] {
        let bytes = image.encode(how).unwrap();
        for cut in [bytes.len() / 3, bytes.len() / 2, bytes.len() - 3] {
            let _ = imgalifier::decode(&bytes[..cut]);
        }
        let mut flipped = bytes;
        for i in (20..flipped.len()).step_by(97) {
            flipped[i] ^= 0x5A;
        }
        let _ = imgalifier::decode(&flipped);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_images_round_trip(width in 1_u32..40, height in 1_u32..40, bits in 2_u8..=16, rgb in any::<bool>(), seed in any::<u32>()) {
        let color = if rgb { ColorType::Rgb } else { ColorType::Gray };
        let samples = noise(width as usize * height as usize * color.channels(), imgalifier::max_value(bits), seed);
        let image = Image::from_samples(width, height, bits, color, samples).unwrap();
        for how in [Encode::JpegLossless { predictor: 1 + (seed % 7) as u8 }, Encode::JpegLs, Encode::Rle] {
            let shape = FrameShape { width, height, bits_stored: bits, color };
            let ts = match how { Encode::JpegLs => TransferSyntax::JpegLsLossless, Encode::Rle => TransferSyntax::RleLossless, _ => TransferSyntax::JpegLossless };
            let bytes = image.encode(how).unwrap();
            let back = decode_frame(ts, &bytes, shape).unwrap();
            prop_assert_eq!(&back, &image, "{:?}", how);
        }
        if width >= 2 && height >= 2 {
            for how in [Encode::Jpeg2000 { resolutions: 6, codeblock: 64 }, Encode::Htj2k { decompositions: 5, rpcl: false }] {
                let back = imgalifier::decode(&image.encode(how).unwrap()).unwrap();
                prop_assert_eq!(&back, &image, "{:?}", how);
            }
        }
    }
}

#[test]
fn fuzz_regressions_are_errors() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/regressions");
    for entry in std::fs::read_dir(dir).unwrap() {
        let data = std::fs::read(entry.unwrap().path()).unwrap();
        // The fuzz target's selector byte comes first.
        let _ = imgalifier::decode(&data[1..]);
        let _ = Decode::new(&data[1..]).format(Format::JpegLossless).run();
    }
}

#[cfg(feature = "raw")]
#[test]
fn raw_rejects_tiff_entries_larger_than_the_file() {
    let data = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/regressions/raw-huge-tiff-entry.bin"),
    )
    .unwrap();
    let error = Decode::new(&data).format(Format::Raw).run().unwrap_err();
    assert!(error.to_string().contains("larger than the file"), "{error}");
}

#[test]
fn extensions_and_media_types() {
    use imgalifier::Format;
    assert_eq!(Format::from_extension(".JPG"), Some(Format::Jpeg));
    assert_eq!(Format::from_extension("tiff"), Some(Format::Tiff));
    assert_eq!(Format::from_extension("lbm"), Some(Format::Ilbm));
    assert_eq!(Format::from_extension("nope"), None);
    assert_eq!(Format::Png.mime_type(), "image/png");
    for format in [Format::Jpeg, Format::Pnm, Format::Hdr, Format::Raw, Format::Dcx] {
        assert_eq!(Format::from_extension(format.extensions()[0]), Some(format));
    }
}
