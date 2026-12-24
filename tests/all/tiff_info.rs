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

/// The file without the tags that say where its picture data is.
fn without_data_offsets(bytes: &[u8]) -> Option<Vec<u8>> {
    const UNKNOWN_TAG: u16 = 65000;
    let little = bytes.starts_with(b"II*\0");
    if !little && !bytes.starts_with(b"MM\0*") {
        return None;
    }
    let short = |at: usize| {
        let b = [bytes[at], bytes[at + 1]];
        if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let long = |at: usize| {
        let (a, b) = (usize::from(short(at)), usize::from(short(at + 2)));
        if little { b << 16 | a } else { a << 16 | b }
    };
    let directory = long(4);
    let mut out = bytes.to_vec();
    for entry in 0..usize::from(short(directory)) {
        let at = directory + 2 + entry * 12;
        if matches!(short(at), 273 | 324) {
            out[at..at + 2].copy_from_slice(&if little {
                UNKNOWN_TAG.to_le_bytes()
            } else {
                UNKNOWN_TAG.to_be_bytes()
            });
        }
    }
    Some(out)
}

/// Every supported compression and colour space, JPEG, `SGILog`, CMYK and `CIELab` included.
#[test]
fn info_reads_nothing_but_the_tags() {
    let mut files = Vec::new();
    tiff_files(Path::new(DATA), &mut files);
    tiff_files(Path::new("tests/corpus/tiff"), &mut files);
    let mut checked = 0;
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        if imagia::Format::detect(&bytes) != Some(imagia::Format::Tiff) {
            continue;
        }
        let (Some(expected), Some(headless)) = (decoded_info(&bytes), without_data_offsets(&bytes)) else {
            continue;
        };
        imagia::decode(&headless).unwrap_err();
        let info = imagia::info(&headless).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(info, expected, "{}", path.display());
        checked += 1;
    }
    assert!(checked > 100, "{checked} files");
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
