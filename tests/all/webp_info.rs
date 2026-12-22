//! `info` reads a WebP's size and layout from its headers; it must agree with what the decoder returns.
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
