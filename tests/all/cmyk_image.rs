//! `ColorType::Cmyk`: read from CMYK and YCCK JPEGs with `Decode::keep_cmyk`, written back by the JPEG encoders, converted to RGB for everything else.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Encode, Image, Subsampling};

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
