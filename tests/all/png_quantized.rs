#![allow(clippy::unwrap_used, reason = "test helpers on known-size buffers")]

use imagia::{ColorType, Decode, Encode, Format, Image, Quantizer};

const SIDE: u32 = 64;
const COLORS: u16 = 16;
const MAX_MEAN_ERROR: f64 = 40.0;

fn gradient() -> Image {
    let data = (0..SIDE * SIDE)
        .flat_map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let noise = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
            [(x * 4) as u8 ^ noise, (y * 4) as u8, ((x + y) * 2) as u8 ^ noise]
        })
        .collect();
    Image::from_u8(SIDE, SIDE, ColorType::Rgb, data).unwrap()
}

fn mean_error(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    a.iter().zip(b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
}

#[test]
fn png_quantized_writes_a_small_palette_png() {
    let image = gradient();
    let lossless = image.encode(Encode::Png).unwrap();
    for dither in [false, true] {
        let bytes = image.encode(Encode::PngQuantized { colors: COLORS, dither }).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Png));
        assert!(
            dither || bytes.len() < lossless.len(),
            "{} {}",
            bytes.len(),
            lossless.len()
        );
        let back = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb);
        let distinct: std::collections::HashSet<_> = back.as_u8().unwrap().chunks(3).collect();
        assert!(distinct.len() <= usize::from(COLORS), "{}", distinct.len());
        assert!(mean_error(&image, &back) < MAX_MEAN_ERROR);
    }
}

#[test]
fn png_quantized_keeps_images_that_already_fit_and_rejects_bad_counts() {
    let flat = Image::from_u8(2, 2, ColorType::Rgb, vec![9; 12]).unwrap();
    let bytes = flat
        .encode(Encode::PngQuantized {
            colors: 2,
            dither: true,
        })
        .unwrap();
    assert_eq!(Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb), flat);
    for colors in [0, 1, 257] {
        flat.encode(Encode::PngQuantized { colors, dither: false }).unwrap_err();
    }
}

#[test]
fn png_quantized_to_uses_fewer_colors_for_a_looser_bound() {
    let image = gradient();
    let distinct = |max_error: u8| {
        let bytes = image
            .encode(Encode::PngQuantizedTo {
                max_colors: 256,
                max_error,
                dither: false,
            })
            .unwrap();
        let back = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb);
        let colors: std::collections::HashSet<_> = back.as_u8().unwrap().chunks(3).collect();
        colors.len()
    };
    let (tight, loose) = (distinct(8), distinct(40));
    assert!(loose < tight, "{loose} {tight}");
    assert!((2..=256).contains(&loose));
}

#[test]
fn png_quantized_with_neuquant_respects_the_colour_count() {
    let image = gradient();
    let bytes = image
        .encode(Encode::PngQuantizedWith {
            colors: COLORS,
            dither: false,
            quantizer: Quantizer::NeuQuant { sample_factor: 1 },
        })
        .unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Png));
    let back = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb);
    let distinct: std::collections::HashSet<_> = back.as_u8().unwrap().chunks(3).collect();
    assert!(distinct.len() <= usize::from(COLORS), "{}", distinct.len());
    assert!(
        mean_error(&image, &back) < MAX_MEAN_ERROR,
        "{}",
        mean_error(&image, &back)
    );
}
