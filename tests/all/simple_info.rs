//! `info` of these formats reads only the headers; it must agree with the decoder, also on the start of a file.
#![cfg(all(feature = "common", feature = "professional"))]
#![allow(clippy::unwrap_used)]
use std::path::{Path, PathBuf};

const EXTENSIONS: [&str; 24] = [
    "gif", "bmp", "qoi", "pbm", "pgm", "ppm", "pam", "pfm", "xv", "tga", "hdr", "dpx", "exr", "dds", "psd", "j2k",
    "j2c", "jp2", "jph", "jhc", "jxl", "avif", "heic", "heif",
];
const HEAD: usize = 4096;

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path
            .extension()
            .is_some_and(|e| EXTENSIONS.iter().any(|wanted| e.eq_ignore_ascii_case(wanted)))
        {
            found.push(path);
        }
    }
}

#[test]
fn info_from_the_headers_matches_the_decoded_picture() {
    let mut found = Vec::new();
    for dir in ["tests/corpus", "tests/corpus_broken", "tests/animation"] {
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir), &mut found);
    }
    assert!(found.len() > 350, "{} files", found.len());
    let (mut checked, mut from_the_start) = (0, 0);
    for file in found {
        let bytes = std::fs::read(&file).unwrap();
        let Ok(image) = imagia::decode(&bytes) else {
            continue;
        };
        let info = imagia::info(&bytes).unwrap();
        let what = file.display();
        assert_eq!((info.width, info.height), (image.width(), image.height()), "{what}");
        assert_eq!((info.channels, info.bits), (image.channels(), image.bits()), "{what}");
        checked += 1;
        // a file manager reads only the start of a big file for its size
        if let Ok(from_head) = imagia::info(&bytes[..HEAD.min(bytes.len() / 2)]) {
            assert_eq!(
                (from_head.width, from_head.height, from_head.channels, from_head.bits),
                (info.width, info.height, info.channels, info.bits),
                "{what}"
            );
            from_the_start += 1;
        }
    }
    assert!(checked > 300, "{checked} decoded");
    assert!(from_the_start > 250, "{from_the_start} sizes from the first bytes");
}
