//! `info` of a TIFF reads the tags of the first directory and must describe exactly what `decode` returns.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Encode, Image, Info};

const DATA: &str = "tests/data";

fn decoded_info(bytes: &[u8]) -> Option<Info> {
    let image = imagia::decode(bytes).ok()?;
    Some(Info {
        format: imagia::Format::Tiff,
        width: image.width(),
        height: image.height(),
        bits: image.bits(),
        channels: image.channels(),
    })
}

fn tiff_files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            tiff_files(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("tif") || ext.eq_ignore_ascii_case("tiff"))
        {
            found.push(path);
        }
    }
}

fn encoded(width: u32, height: u32, bits: u8, color: ColorType) -> Vec<u8> {
    let max = (1u32 << bits) - 1;
    let samples = (0..width * height * color.channels() as u32)
        .map(|i| (i * 37 % (max + 1)) as u16)
        .collect();
    Image::from_samples(width, height, bits, color, samples)
        .unwrap()
        .encode(Encode::Tiff)
        .unwrap()
}

#[test]
fn info_describes_what_decode_returns_for_every_test_file() {
    let mut files = Vec::new();
    tiff_files(Path::new(DATA), &mut files);
    assert!(files.len() > 30, "{}", files.len());
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        if imagia::Format::detect(&bytes) != Some(imagia::Format::Tiff) {
            continue;
        }
        if let Some(expected) = decoded_info(&bytes) {
            assert_eq!(imagia::info(&bytes).unwrap(), expected, "{}", path.display());
        }
    }
}

#[test]
fn info_describes_what_decode_returns_for_every_written_layout() {
    for (bits, color) in [
        (1, ColorType::Gray),
        (2, ColorType::Gray),
        (4, ColorType::Gray),
        (8, ColorType::Gray),
        (16, ColorType::Gray),
        (8, ColorType::GrayAlpha),
        (16, ColorType::GrayAlpha),
        (8, ColorType::Rgb),
        (16, ColorType::Rgb),
        (8, ColorType::Rgba),
        (16, ColorType::Rgba),
    ] {
        let bytes = encoded(13, 5, bits, color);
        assert_eq!(
            imagia::info(&bytes).unwrap(),
            decoded_info(&bytes).unwrap(),
            "{bits}-bit {color:?}"
        );
    }
}

#[test]
fn info_does_not_need_the_image_data() {
    let mut bytes = encoded(64, 64, 8, ColorType::Rgb);
    let expected = decoded_info(&bytes).unwrap();
    let data_end = bytes.len() / 4 * 3..bytes.len();
    bytes.truncate(data_end.start);
    imagia::decode(&bytes).unwrap_err();
    assert_eq!(imagia::info(&bytes).unwrap(), expected);
}
