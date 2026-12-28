//! `info` reads a WebP's size and layout from its headers (it must agree with the decoder), and the scaled lossy decode.
#![cfg(feature = "webp")]
#![allow(clippy::unwrap_used)]
use std::path::Path;

fn webp_files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            webp_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "webp") {
            found.push(path);
        }
    }
}

#[test]
fn webp_info_from_the_headers_matches_the_decoded_picture() {
    let mut files = Vec::new();
    for dir in ["tests/corpus/webp", "tests/animation", "tests/metadata"] {
        webp_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir), &mut files);
    }
    assert!(files.len() > 20, "{} files", files.len());
    let mut from_the_start = 0;
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        let Ok(image) = imagia::decode(&bytes) else {
            continue;
        };
        let info = imagia::info(&bytes).unwrap();
        let what = file.display();
        assert_eq!((info.width, info.height), (image.width(), image.height()), "{what}");
        assert_eq!((info.channels, info.bits), (image.channels(), image.bits()), "{what}");
        // a file manager reads only the start of a big file for its size
        if let Ok(from_head) = imagia::info(&bytes[..bytes.len() * 2 / 3]) {
            assert_eq!(
                (from_head.width, from_head.height, from_head.channels),
                (info.width, info.height, info.channels),
                "{what}"
            );
            from_the_start += 1;
        }
    }
    assert!(from_the_start > 20, "{from_the_start} sizes from the first two thirds");
}

/// At an eighth a lossy picture is decoded without the loop filter; the shrunk result must stay close to the full
/// decode shrunk (this noise-like picture at quality 30 is a hard case: a photograph at quality 85 differs by at most
/// 5 levels, 0.24 on average), and a quarter is exact.
#[test]
fn a_shrunk_lossy_webp_stays_close_to_the_full_decode_shrunk() {
    let (width, height) = (320_u32, 200_u32);
    let samples = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            [
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x ^ y) & 0xFF) as u8,
            ]
        })
        .collect();
    let image = imagia::Image::from_u8(width, height, imagia::ColorType::Rgb, samples).unwrap();
    let bytes = image.encode(imagia::Encode::WebpLossy { quality: 30 }).unwrap();
    let full = imagia::decode(&bytes).unwrap();
    for (scale, factor) in [(imagia::Scale::Quarter, 4), (imagia::Scale::Eighth, 8)] {
        let small = imagia::decode_scaled(&bytes, scale).unwrap();
        let expected = imagia::ops::downscale_box(&full, factor);
        let (a, b) = (small.samples_u16(), expected.samples_u16());
        assert_eq!(a.len(), b.len());
        let diffs: Vec<u16> = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).collect();
        let worst = diffs.iter().max().copied().unwrap_or(0);
        let mean = diffs.iter().map(|&d| f64::from(d)).sum::<f64>() / diffs.len() as f64;
        let (worst_allowed, mean_allowed) = if factor == 8 { (40, 5.0) } else { (0, 0.0) };
        assert!(
            worst <= worst_allowed && mean <= mean_allowed,
            "{scale:?}: worst {worst}, mean {mean:.2}"
        );
    }
}

#[test]
fn info_of_an_animation_needs_only_its_header() {
    for (color, channels) in [(imagia::ColorType::Rgb, 3), (imagia::ColorType::Rgba, 4)] {
        let frames: Vec<_> = (0..3u8)
            .map(|n| imagia::Frame {
                image: imagia::Image::from_u8(9, 7, color, vec![n * 60; 9 * 7 * channels]).unwrap(),
                delay_ms: 10,
            })
            .collect();
        let bytes = imagia::encode_frames(&frames, imagia::Encode::Webp, 0).unwrap();
        let first_frame = bytes.windows(4).position(|kind| kind == b"ANMF").unwrap();
        let info = imagia::info(&bytes[..first_frame + 12]).unwrap();
        assert_eq!((info.width, info.height, info.bits), (9, 7, 8), "{color:?}");
        assert_eq!(info.channels, channels, "{color:?}");
        assert_eq!(info, imagia::info(&bytes).unwrap(), "{color:?}");
        assert_eq!(imagia::decode(&bytes).unwrap().channels(), channels, "{color:?}");
    }
}
