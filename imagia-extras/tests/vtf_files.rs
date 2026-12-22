//! VTF files decode to what srctools reads (frame 0, first face, largest mip, as RGBA PNG next to each file): five
//! samples of srctools' tests (DXT1, BGRA4444, ARGB8888 stored as G, B, A, R, BGR888 bluescreen, A8) and cube maps
//! (7 faces before 7.5, 6 in 7.5) and multi-frame files written by srctools (`tmp/scratch/python/vtf/testdata.py`).
#![cfg(feature = "vtf")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::legacy::Decode;
use imagia::{ColorType, Image};

fn rgba(image: &Image) -> Vec<[u8; 4]> {
    let samples = image.as_u8().expect("8-bit");
    match image.color() {
        ColorType::Cmyk => Vec::new(),
        ColorType::Gray => samples.iter().map(|&v| [v, v, v, 255]).collect(),
        ColorType::GrayAlpha => samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        ColorType::Rgb => samples
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        ColorType::Rgba => samples.as_chunks::<4>().0.to_vec(),
    }
}

#[test]
fn vtf_files_match_srctools() {
    let dir = format!("{}/tests/corpus/vtf", env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "vtf") {
            continue;
        }
        let name = path.display().to_string();
        let ours = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
        let reference = Decode::new(&std::fs::read(format!("{name}.png")).unwrap())
            .run()
            .unwrap();
        assert_eq!(
            (ours.width(), ours.height()),
            (reference.width(), reference.height()),
            "{name}"
        );
        assert_eq!(rgba(&ours), rgba(&reference), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 8);
}
