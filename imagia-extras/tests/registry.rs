//! What imagia's `info`, `frame_count`, `decode_float`, `Decode::frames` and `decode` make of the formats of this crate after `register_all`.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Format, Image};
use imagia_extras::{ktx, pcx, register_all};

fn gradient(width: u32, height: u32) -> Image {
    let samples = (0..width * height * 3).map(|i| (i * 5 % 251) as u8).collect();
    Image::from_u8(width, height, ColorType::Rgb, samples).unwrap()
}

#[test]
fn info_describes_a_file_without_a_built_in_format() {
    register_all();
    let bytes = pcx::encode(&gradient(40, 30)).unwrap();
    let info = imagia::info(&bytes).unwrap();
    assert_eq!(
        (info.format, info.width, info.height, info.bits, info.channels),
        (Format::Custom, 40, 30, 8, 3)
    );
}

#[test]
fn built_in_files_are_left_to_imagia() {
    register_all();
    let png = gradient(8, 8).encode(imagia::Encode::Png).unwrap();
    assert_eq!(imagia::info(&png).unwrap().format, Format::Png);
    assert_eq!(imagia::frame_count(&png).unwrap(), 1);
}

#[test]
fn frame_count_and_frames_see_every_mip_level_of_a_ktx_file() {
    register_all();
    let bytes = ktx::encode2(&gradient(8, 4), ktx::Supercompression::None, true).unwrap();
    assert_eq!(imagia::frame_count(&bytes).unwrap(), 4);
    let frames = Decode::new(&bytes).frames().unwrap();
    assert_eq!(
        frames
            .iter()
            .map(|f| (f.image.width(), f.image.height()))
            .collect::<Vec<_>>(),
        [(8, 4), (4, 2), (2, 1), (1, 1)]
    );
}

#[test]
fn a_single_picture_format_counts_one_frame() {
    register_all();
    let bytes = pcx::encode(&gradient(10, 10)).unwrap();
    assert_eq!(imagia::frame_count(&bytes).unwrap(), 1);
}

#[test]
fn decode_float_keeps_the_range_of_float_formats() {
    register_all();
    let data = vec![-3.5, 0.25, 700.0, 1.0, 2.0, 3.0];
    let image = imagia::FloatImage::new(2, 1, ColorType::Rgb, data.clone()).unwrap();
    let bytes = imagia_extras::fits::encode_float(&image);
    assert_eq!(imagia::decode_float(&bytes).unwrap().data(), data);
}

#[test]
fn the_name_of_a_custom_format_is_available() {
    register_all();
    let bytes = pcx::encode(&gradient(10, 10)).unwrap();
    assert_eq!(imagia::custom_format_name(&bytes).as_deref(), Some("pcx"));
    assert_eq!(imagia::custom_format_name(b"not an image"), None);
}

#[test]
fn header_info_equals_the_decoded_picture() {
    use imagia_extras::{Format as Extra, default_options};
    let options = default_options();
    let mut checked = 0;
    let check = |format: Extra, name: &str, bytes: &[u8]| {
        let Some(info) = format.info(bytes, &options) else {
            return false;
        };
        let image = format.decode(bytes, &options).unwrap();
        let got = (info.unwrap().width, image.width());
        assert_eq!(got.0, got.1, "{name} width");
        let info = format.info(bytes, &options).unwrap().unwrap();
        assert_eq!(
            (info.width, info.height, info.bits, info.channels),
            (image.width(), image.height(), image.bits(), image.channels()),
            "{name}"
        );
        true
    };
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    for dir in std::fs::read_dir(&root).unwrap() {
        let dir = dir.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            if let Some(format) = Extra::detect(&bytes)
                && format.decode(&bytes, &options).is_ok()
                && check(format, &path.display().to_string(), &bytes)
            {
                checked += 1;
            }
        }
    }
    for &format in Extra::ALL {
        for image in [
            gradient(61, 37),
            gradient(61, 37).to_color(ColorType::Gray),
            gradient(64, 48).to_color(ColorType::Rgba),
        ] {
            if let Ok(bytes) = format.encode(&image)
                && format.decode(&bytes, &options).is_ok()
                && check(format, &format!("{format:?}"), &bytes)
            {
                checked += 1;
            }
        }
    }
    assert!(checked > 40, "{checked} files checked");
}
