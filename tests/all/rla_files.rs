//! Wavefront RLA files written by OpenImageIO (8 and 16-bit integer, float, a data window inside the full window) decode
//! to OpenImageIO's float read (`.f32`: a line `width height channels`, then little-endian f32), and two Softimage PIC
//! files written by this crate from the maintainer's photo decode to its 8-bit read (`.u8`, the same layout with bytes)
//! (`tmp/scratch/python/oiio/testdata.py`).
#![cfg(all(feature = "rla", feature = "softimage", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{Decode, decode_float};

fn dir() -> String {
    format!("{}/tests/data/rla", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn rla_files_match_openimageio() {
    let mut checked = 0;
    for entry in std::fs::read_dir(dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rla") {
            continue;
        }
        let name = path.display().to_string();
        let ours = decode_float(&std::fs::read(&path).unwrap()).unwrap();
        let reference = std::fs::read(format!("{name}.f32")).unwrap();
        let split = reference.iter().position(|&b| b == b'\n').unwrap();
        let dims: Vec<usize> = std::str::from_utf8(&reference[..split])
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(
            [ours.width() as usize, ours.height() as usize, ours.channels()],
            dims[..],
            "{name}"
        );
        let want = reference[split + 1..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c));
        for (i, (o, r)) in ours.data().iter().zip(want).enumerate() {
            assert!((o - r).abs() < 1e-6, "{name} sample {i}: {o} vs {r}");
        }
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[test]
fn softimage_files_match_openimageio() {
    for name in ["imagia_rgb.pic", "imagia_rgb_flat.pic"] {
        let ours = Decode::new(&std::fs::read(format!("{}/{name}", dir())).unwrap())
            .run()
            .unwrap();
        let reference = std::fs::read(format!("{}/{name}.u8", dir())).unwrap();
        let split = reference.iter().position(|&b| b == b'\n').unwrap();
        let dims = format!("{} {} {}", ours.width(), ours.height(), ours.channels());
        assert_eq!(std::str::from_utf8(&reference[..split]).unwrap(), dims, "{name}");
        assert_eq!(ours.as_u8().unwrap(), &reference[split + 1..], "{name}");
    }
}
