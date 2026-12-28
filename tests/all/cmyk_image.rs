//! `ColorType::Cmyk`: read from CMYK and YCCK JPEGs with `Decode::keep_cmyk`, written back by the JPEG encoders, converted to RGB for everything else.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Encode, Image, Scale, Subsampling, Verdict};

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus/jpeg")
            .join(name),
    )
    .unwrap()
}

fn inks(width: u32, height: u32, bits: u8) -> Image {
    let max = (1_u32 << bits) - 1;
    let samples = (0..width * height * 4)
        .map(|i| {
            let (x, y) = (i / 4 % width, i / 4 / width);
            ((x * 5 + y * 3 + (i % 4) * 40) * max / 255 % (max + 1)) as u16
        })
        .collect();
    Image::from_samples(width, height, bits, ColorType::Cmyk, samples).unwrap()
}

fn mean_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
}

#[test]
fn keep_cmyk_reads_the_inks_and_converts_like_the_default_decode() {
    for name in [
        "src00-64x48-cmyk.jpg",
        "src00-64x48-magick-ycck.jpg",
        "src00-64x48-pillow-cmyk-adobe.jpg",
    ] {
        let bytes = corpus(name);
        let kept = Decode::new(&bytes).keep_cmyk(true).run().unwrap();
        assert_eq!(kept.color(), ColorType::Cmyk, "{name}");
        let (w, h, _, raw) = imagia::decode_jpeg_cmyk16(&bytes).unwrap();
        assert_eq!((kept.width(), kept.height()), (w, h));
        assert_eq!(kept.samples_u16(), raw, "{name}");
        assert_eq!(
            kept.to_color(ColorType::Rgb),
            Decode::new(&bytes).run().unwrap(),
            "{name}"
        );
        let half = Decode::new(&bytes)
            .keep_cmyk(true)
            .scale(imagia::Scale::Half)
            .run()
            .unwrap();
        assert_eq!((half.width(), half.height()), (32, 24), "{name}");
    }
    let gray = corpus("src00-64x48-444-q90.jpg");
    assert_eq!(
        Decode::new(&gray).keep_cmyk(true).run().unwrap().color(),
        ColorType::Rgb
    );
}

#[test]
fn jpeg_encoders_write_cmyk_and_ycck_images() {
    for bits in [8_u8, 12] {
        let image = inks(40, 24, bits);
        let plain = image
            .encode(Encode::Jpeg {
                quality: 95,
                subsampling: Subsampling::S444,
            })
            .unwrap();
        let back = Decode::new(&plain).keep_cmyk(true).run().unwrap();
        assert_eq!((back.color(), back.bits()), (ColorType::Cmyk, bits));
        let max = f64::from(image.max_value());
        assert!(mean_error(&back, &image) / max < 0.03, "{bits} bit plain CMYK");
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let ycck = image
                .encode(Encode::JpegYcck {
                    quality: 95,
                    subsampling,
                })
                .unwrap();
            let back = Decode::new(&ycck).keep_cmyk(true).run().unwrap();
            assert!(
                mean_error(&back, &image) / max < 0.06,
                "{bits} bit YCCK {subsampling:?}"
            );
        }
    }
    let rgb = Image::from_u8(8, 8, ColorType::Rgb, vec![90; 192]).unwrap();
    let ycck = rgb
        .encode(Encode::JpegYcck {
            quality: 95,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let back = Decode::new(&ycck).keep_cmyk(true).run().unwrap();
    assert_eq!(back.color(), ColorType::Cmyk);
    assert!(mean_error(&Decode::new(&ycck).run().unwrap(), &rgb) < 3.0);
    inks(16, 16, 8)
        .encode(Encode::JpegOptimized {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap_err();
}

#[cfg(feature = "png")]
#[test]
fn other_encoders_get_the_image_as_rgb() {
    let image = inks(20, 10, 8);
    let png = image.encode(Encode::Png).unwrap();
    assert_eq!(imagia::decode(&png).unwrap(), image.to_color(ColorType::Rgb));
}

#[test]
fn colour_conversions_round_trip_pure_inks() {
    let image = Image::from_u8(
        4,
        1,
        ColorType::Cmyk,
        vec![0, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255, 0, 255, 255, 0],
    )
    .unwrap();
    let rgb = image.to_color(ColorType::Rgb);
    assert_eq!(rgb.as_u8().unwrap(), [255, 255, 255, 0, 255, 255, 0, 0, 0, 255, 0, 0]);
    let gray = image.to_color(ColorType::Gray);
    assert_eq!(gray.as_u8().unwrap()[0], 255);
    assert_eq!(rgb.to_color(ColorType::Cmyk).to_color(ColorType::Rgb), rgb);
}

#[test]
fn strict_and_limits_apply_to_kept_inks() {
    let file = imagia::encode_jpeg_cmyk(32, 16, &[10u8, 200, 90, 0].repeat(32 * 16), 90, false).unwrap();
    let keep = |bytes| Decode::new(bytes).keep_cmyk(true);
    keep(&file).strict(true).run().unwrap();
    let cut = &file[..file.len() - 2];
    keep(cut).run().unwrap();
    keep(cut).strict(true).run().unwrap_err();
    let limits = imagia::Limits {
        max_side: 16,
        ..imagia::Limits::default()
    };
    keep(&file).limits(limits).run().unwrap_err();
}

/// `file` with 32 one bits in the middle of its first scan, which no Huffman code starts with.
fn with_a_bad_code(file: &[u8]) -> Vec<u8> {
    let scan = file.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let middle = usize::midpoint(scan, file.len());
    let mut damaged = file.to_vec();
    damaged[middle..middle + 8].copy_from_slice(&[0xFF, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0]);
    damaged
}

#[test]
fn partial_keeps_the_inks_of_the_readable_rows() {
    const SIDE: u32 = 96;
    let subsampling = Subsampling::S444;
    let (plain, ycck) = (
        Encode::Jpeg {
            quality: 90,
            subsampling,
        },
        Encode::JpegYcck {
            quality: 90,
            subsampling,
        },
    );
    for (bits, encode) in [(8, plain), (8, ycck), (12, plain), (12, ycck)] {
        let file = inks(SIDE, SIDE, bits).encode(encode).unwrap();
        let whole = Decode::new(&file).keep_cmyk(true).run().unwrap();
        assert_eq!((whole.color(), whole.bits()), (ColorType::Cmyk, bits), "{encode:?}");
        let report = Decode::new(&with_a_bad_code(&file)).keep_cmyk(true).run_report();
        assert_eq!(report.verdict, Verdict::Partial, "{encode:?}");
        let (image, extent) = (report.image.unwrap(), report.extent.unwrap());
        assert_eq!((image.color(), image.height()), (ColorType::Cmyk, SIDE), "{encode:?}");
        let valid = extent.valid_rows;
        assert!((16..80).contains(&valid), "{bits} bits {encode:?}: {valid} rows");
        let samples = valid * SIDE as usize * 4;
        assert!(
            image.samples_u16()[..samples] == whole.samples_u16()[..samples],
            "{encode:?}"
        );
    }
}

#[test]
fn partial_keeps_the_inks_of_a_cut_arithmetic_file() {
    for name in ["cmyk", "magick-ycck"] {
        let file = corpus(&format!("src00-64x48-jpegtran-arithmetic-{name}.jpg"));
        let whole = Decode::new(&file).keep_cmyk(true).run().unwrap();
        let report = Decode::new(&file[..file.len() * 2 / 3]).keep_cmyk(true).run_report();
        let (image, extent) = (report.image.unwrap(), report.extent.unwrap());
        assert_eq!(image.color(), ColorType::Cmyk, "{name}");
        assert!((8..48).contains(&extent.valid_rows), "{name}: {extent:?}");
        let samples = extent.valid_rows * 64 * 4;
        assert_eq!(
            image.as_u8().unwrap()[..samples],
            whole.as_u8().unwrap()[..samples],
            "{name}"
        );
    }
}

#[cfg(feature = "metadata")]
#[test]
fn partial_converts_the_readable_inks_through_their_profile() {
    const SIDE: u32 = 96;
    let icc = include_bytes!("../data/icc_lut/mft2-lab-cmyk.icc").to_vec();
    let metadata = imagia::Metadata {
        icc: Some(icc),
        ..imagia::Metadata::default()
    };
    let file = inks(SIDE, SIDE, 8)
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let file = imagia::embed_metadata(&file, &metadata).unwrap();
    let damaged = with_a_bad_code(&file);
    for scale in [Scale::Full, Scale::Half] {
        let decode = |bytes| Decode::new(bytes).to_srgb(true).scale(scale);
        let whole = decode(&file[..]).run().unwrap();
        let report = decode(&damaged[..]).run_report();
        let (image, extent) = (report.image.unwrap(), report.extent.unwrap());
        assert!(extent.valid_rows > 8, "{extent:?}");
        let samples = extent.valid_rows * whole.width() as usize * 3;
        assert_eq!(image.as_u8().unwrap()[..samples], whole.as_u8().unwrap()[..samples]);
    }
}
