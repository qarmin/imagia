//! `Encode::Astc`: written `.astc` files decode with our decoder to something close to the source.
#![cfg(feature = "astc")]
#![allow(clippy::unwrap_used)]

mod common;

use common::legacy::{Encode, XEncode};
use imagia::{ColorType, Image};
use imagia_extras::Format;

const FOOTPRINTS: [(u8, u8); 14] = [
    (4, 4),
    (5, 4),
    (5, 5),
    (6, 5),
    (6, 6),
    (8, 5),
    (8, 6),
    (8, 8),
    (10, 5),
    (10, 6),
    (10, 8),
    (10, 10),
    (12, 10),
    (12, 12),
];

fn smooth(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels() as u32;
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..channels {
                let v = 40.0
                    + 120.0 * (x as f32 / w as f32)
                    + 60.0 * (y as f32 / h as f32) * (c + 1) as f32 / channels as f32
                    + 20.0 * ((x + 2 * y) as f32 * 0.3).sin();
                samples.push(v.clamp(0.0, 255.0) as u8);
            }
        }
    }
    Image::from_u8(w, h, color, samples).unwrap()
}

fn psnr(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    assert_eq!(a.len(), b.len());
    let mse = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    if mse == 0.0 {
        99.0
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

fn round_trip(image: &Image, (block_width, block_height): (u8, u8)) -> Image {
    let bytes = image
        .xencode(Encode::Astc {
            block_width,
            block_height,
        })
        .unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Astc));
    let back = common::try_decode(&bytes).unwrap();
    assert_eq!((back.width(), back.height()), (image.width(), image.height()));
    back
}

#[test]
fn smooth_images_decode_close_to_the_source_for_every_footprint() {
    let image = smooth(61, 47, ColorType::Rgb);
    let rgba = image.to_color(ColorType::Rgba);
    for footprint in FOOTPRINTS {
        let back = round_trip(&image, footprint).to_color(ColorType::Rgb);
        let quality = psnr(&image, &back);
        let floor = if footprint.0 * footprint.1 <= 25 { 38.0 } else { 30.0 };
        assert!(quality > floor, "{footprint:?}: {quality:.1} dB");
        let back = round_trip(&rgba, footprint).to_color(ColorType::Rgba);
        assert!(psnr(&rgba, &back) > floor - 2.0, "{footprint:?} rgba");
    }
}

#[test]
fn flat_blocks_are_exact_and_gray_images_stay_gray() {
    let flat = Image::from_u8(13, 9, ColorType::Rgba, [10, 200, 30, 128].repeat(13 * 9)).unwrap();
    assert_eq!(round_trip(&flat, (6, 6)), flat);
    let gray = smooth(32, 32, ColorType::Gray);
    let back = round_trip(&gray, (4, 4));
    let samples = back.samples_u16();
    assert!(samples.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255));
    assert!(psnr(&gray.to_color(ColorType::Rgba), &back) > 38.0);
}

#[test]
fn translucent_pictures_keep_their_alpha() {
    let (w, h) = (24u32, 24u32);
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            samples.extend([(x * 9 + y) as u8, (60 + x * 4) as u8, 90, (255 - x * 8 - y) as u8]);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgba, samples).unwrap();
    let back = round_trip(&image, (5, 5));
    assert!(psnr(&image, &back) > 36.0);
}

#[test]
fn alpha_unrelated_to_colour_uses_its_own_weights() {
    let (w, h) = (32u32, 32u32);
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            samples.extend([(x * 7) as u8, (x * 7) as u8, (20 + x * 5) as u8, (y * 8) as u8]);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgba, samples).unwrap();
    let back = round_trip(&image, (8, 8));
    let q = psnr(&image, &back);
    assert!(q > 32.0, "{q:.1} dB");
}

#[test]
fn unknown_footprints_are_refused() {
    let image = smooth(8, 8, ColorType::Rgb);
    let how = Encode::Astc {
        block_width: 7,
        block_height: 7,
    };
    image.xencode(how).unwrap_err();
}

fn partition_counts(bytes: &[u8]) -> [usize; 4] {
    let mut counts = [0; 4];
    for block in bytes[16..].as_chunks::<16>().0 {
        let mode = u16::from_le_bytes([block[0], block[1]]) & 0x7FF;
        if mode & 0x1FF != 0x1FC {
            counts[((block[1] >> 3) & 3) as usize] += 1;
        }
    }
    counts
}

fn regions(w: u32, h: u32, alpha: bool) -> Image {
    let channels = if alpha { 4 } else { 3 };
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x as i32 + y as i32, x as i32 - y as i32);
            let rgb = match (a % 24 < 12, b.rem_euclid(24) < 12) {
                (true, true) => [230, 40, 20],
                (true, false) => [20, 200, 60],
                (false, true) => [30, 40, 220],
                (false, false) => [210, 210, 30],
            };
            samples.extend(rgb);
            if channels == 4 {
                samples.push(if a % 24 < 12 { 255 } else { 90 });
            }
        }
    }
    Image::from_u8(w, h, if alpha { ColorType::Rgba } else { ColorType::Rgb }, samples).unwrap()
}

#[test]
fn blocks_with_several_colour_regions_use_partitions() {
    // floors sit above what one partition reaches (16.9, 19.9, 18.2, 38.6 and 15.1 dB)
    let cases = [
        (false, (8, 8), 21.0),
        (false, (6, 6), 35.0),
        (false, (4, 4), 28.0),
        (true, (6, 6), 39.0),
        (true, (10, 10), 16.5),
    ];
    for (alpha, footprint, floor) in cases {
        let image = regions(32, 24, alpha);
        let (block_width, block_height) = footprint;
        let bytes = image
            .xencode(Encode::Astc {
                block_width,
                block_height,
            })
            .unwrap();
        let counts = partition_counts(&bytes);
        assert!(counts[1] + counts[2] > 0, "{alpha} {footprint:?}: {counts:?}");
        let back = common::try_decode(&bytes).unwrap();
        let color = if alpha { ColorType::Rgba } else { ColorType::Rgb };
        let q = psnr(&image, &back.to_color(color));
        assert!(q > floor, "{alpha} {footprint:?}: {q:.1} dB {counts:?}");
    }
}
