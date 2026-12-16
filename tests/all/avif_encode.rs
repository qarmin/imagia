//! AVIF files written by `Encode::Avif` (vendored rav1e) read back through the AVIF decoder.

#![cfg(feature = "avif-encode")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Format, Image};

fn gradient(width: u32, height: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            for c in 0..channels {
                let v = match c {
                    0 => x * 255 / width,
                    1 => y * 255 / height,
                    2 => 128 + (x + y) % 32,
                    _ => 255 - (x * 255 / width) / 2,
                };
                data.push(v as u8);
            }
        }
    }
    Image::from_u8(width, height, color, data).unwrap()
}

fn avif(quality: u8, bits: u8) -> Encode {
    Encode::Avif {
        quality,
        speed: 10,
        alpha_quality: 90,
        bits,
    }
}

fn mean_abs_error(a: &Image, b: &Image) -> f64 {
    let normalised = |image: &Image| -> Vec<f64> {
        let max = f64::from(image.max_value());
        image
            .samples_u16()
            .iter()
            .map(|&v| f64::from(v) / max * 255.0)
            .collect()
    };
    let (a, b) = (normalised(a), normalised(b));
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

#[test]
fn round_trips_every_colour_type() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        for bits in [8, 10] {
            let image = gradient(64, 48, color);
            let bytes = image.encode(avif(95, bits)).unwrap();
            assert_eq!(Format::detect(&bytes), Some(Format::Avif));
            let back = imagia::decode(&bytes).unwrap();
            assert_eq!((back.width(), back.height()), (64, 48), "{color:?} {bits}");
            assert_eq!(back.color(), color, "{color:?} {bits}");
            let error = mean_abs_error(&image, &back);
            assert!(error < 4.0, "{color:?} {bits}: mean error {error}");
        }
    }
}

#[test]
fn odd_sizes_work() {
    let image = gradient(37, 23, ColorType::Rgb);
    let back = imagia::decode(&image.encode(avif(90, 8)).unwrap()).unwrap();
    assert_eq!((back.width(), back.height()), (37, 23));
}

#[test]
fn opaque_alpha_is_left_out() {
    let mut image = gradient(32, 32, ColorType::Rgba);
    for px in image.as_u8_mut().unwrap().as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let with = image.encode(avif(80, 8)).unwrap();
    let rgb = image.to_color(ColorType::Rgb).encode(avif(80, 8)).unwrap();
    assert_eq!(with.len(), rgb.len());
}

#[test]
fn lower_quality_is_smaller() {
    let image = gradient(96, 96, ColorType::Rgb);
    let high = image.encode(avif(95, 8)).unwrap().len();
    let low = image.encode(avif(20, 8)).unwrap().len();
    assert!(low < high, "{low} >= {high}");
}

#[test]
fn threads_do_not_change_the_picture_size() {
    let image = gradient(64, 64, ColorType::Rgb);
    let one = imagia::decode(&image.encode_threaded(avif(80, 8), 1).unwrap()).unwrap();
    let many = imagia::decode(&image.encode_threaded(avif(80, 8), 4).unwrap()).unwrap();
    assert_eq!((one.width(), one.height()), (many.width(), many.height()));
}

#[test]
fn bad_settings_are_refused() {
    let image = gradient(8, 8, ColorType::Rgb);
    for how in [avif(0, 8), avif(101, 8), avif(80, 12)] {
        image.encode(how).unwrap_err();
    }
    let slow = Encode::Avif {
        quality: 80,
        speed: 0,
        alpha_quality: 80,
        bits: 8,
    };
    image.encode(slow).unwrap_err();
}
