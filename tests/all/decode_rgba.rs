//! `Decode::run_rgba_into`: the same pixels as `run` widened to RGBA8, for every kind of JPEG the own decoder writes
//! straight into the buffer and for the formats that go through `run`.
#![cfg(all(feature = "jpeg", feature = "png", feature = "tiff"))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Encode, Image, Scale, Subsampling};

fn corpus(dir: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(dir);
    std::fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (path.display().to_string(), std::fs::read(&path).unwrap())
        })
        .collect()
}

fn same_as_run(name: &str, decode: &Decode<'_>, buffer: &mut Vec<u8>) {
    let Ok(expected) = decode.clone().run() else {
        return;
    };
    let info = decode.clone().run_rgba_into(buffer).unwrap();
    assert_eq!(
        (info.width, info.height, info.channels, info.bits),
        (expected.width(), expected.height(), 4, 8),
        "{name}"
    );
    assert!(*buffer == expected.into_rgba8(), "{name}");
}

#[test]
fn every_corpus_file_matches_run() {
    let mut buffer = Vec::new();
    let mut checked = 0;
    for dir in ["jpeg", "png", "tiff"] {
        for (name, bytes) in corpus(dir) {
            for threads in [1, 8] {
                same_as_run(&name, &Decode::new(&bytes).threads(threads), &mut buffer);
            }
            if dir == "jpeg" {
                for scale in [Scale::Half, Scale::Eighth] {
                    same_as_run(&name, &Decode::new(&bytes).scale(scale), &mut buffer);
                }
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn a_large_jpeg_with_restart_markers_decodes_in_bands_into_rgba() {
    let (w, h) = (1024, 768);
    let data = (0..w * h * 3).map(|i| (i * 31 / 7 % 256) as u8).collect();
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    for color in [ColorType::Rgb, ColorType::Gray] {
        let source = if color == ColorType::Gray {
            image.to_gray8()
        } else {
            image.clone()
        };
        let bytes = source
            .encode(Encode::JpegRestart {
                quality: 85,
                subsampling: Subsampling::S420,
                interval: 4,
                optimize: false,
            })
            .unwrap();
        let mut buffer = Vec::with_capacity(w as usize * h as usize * 4);
        let address = buffer.as_ptr();
        same_as_run("restart", &Decode::new(&bytes).threads(4), &mut buffer);
        assert_eq!(buffer.as_ptr(), address, "{color:?}: the allocation is reused");
    }
}
