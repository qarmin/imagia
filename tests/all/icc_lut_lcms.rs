//! Lookup table profiles (`mft1`, `mft2`, `mAB `, `mBA `, both connection spaces, one to four channels) against the colours lcms2
//! gives for them; `scripts/make_icc_lut_fixtures.py` writes the profiles and the expected values.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image, RenderingIntent, cmyk_to_srgb_with, convert_profile_with, to_srgb_with};

use crate::icc::{SRGB, rgb_profile, srgb_curve};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/icc_lut");
const INTENT: RenderingIntent = RenderingIntent::RelativeColorimetric;
/// lcms works with 16-bit integers between the stages.
const TOLERANCE: u8 = 1;

fn numbers(text: &str) -> Vec<u8> {
    text.split(' ').map(|n| n.parse().unwrap()).collect()
}

fn pixel(samples: &[u8]) -> Image {
    let color = match samples.len() {
        1 => ColorType::Gray,
        3 => ColorType::Rgb,
        _ => ColorType::Cmyk,
    };
    Image::from_u8(1, 1, color, samples.to_vec()).unwrap()
}

#[test]
fn lookup_tables_give_the_colours_of_lcms() {
    let srgb = rgb_profile(SRGB.0, SRGB.1, SRGB.2, &srgb_curve);
    let expected = std::fs::read_to_string(format!("{DIR}/expected.tsv")).unwrap();
    let mut wrong = Vec::new();
    for line in expected.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let icc = std::fs::read(format!("{DIR}/{}.icc", fields[0])).unwrap();
        let (input, output) = (numbers(fields[2]), numbers(fields[3]));
        let image = pixel(&input);
        let results = match (fields[1], input.len()) {
            ("from-srgb", _) => vec![convert_profile_with(&image, &srgb, &icc, INTENT).unwrap()],
            (_, 4) => vec![
                convert_profile_with(&image, &icc, &srgb, INTENT).unwrap(),
                cmyk_to_srgb_with(1, 1, 8, &image.samples_u16(), &icc, INTENT).unwrap(),
            ],
            // `to_srgb_with` keeps gray pictures gray
            (_, 1) => vec![convert_profile_with(&image, &icc, &srgb, INTENT).unwrap()],
            _ => vec![
                convert_profile_with(&image, &icc, &srgb, INTENT).unwrap(),
                to_srgb_with(&image, &icc, INTENT).unwrap(),
            ],
        };
        for result in results {
            let got = result.as_u8().unwrap();
            if got.len() != output.len() || got.iter().zip(&output).any(|(a, b)| a.abs_diff(*b) > TOLERANCE) {
                wrong.push(format!("{line}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
