//! NRRD files written by `pynrrd` and `SimpleITK` (raw, gzip, bzip2, both byte orders, line skip, every integer width,
//! floats, channel kinds, volumes) and hand-made ascii and hex twins decode to the samples pynrrd reads (`.ref`: a
//! line `width height channels kind`, then the first slice as u8, u16 or f32; signed integers shifted by half their
//! range, 32 and 64-bit ones in their top 16 bits; `tmp/scratch/python/nrrd/testdata.py`).
#![cfg(feature = "nrrd")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use imagia_extras::{default_options, nrrd};

#[test]
fn nrrd_files_match_pynrrd() {
    let dir = format!("{}/tests/corpus/nrrd", env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ref") {
            continue;
        }
        let name = path.display().to_string();
        let bytes = std::fs::read(&path).unwrap();
        let reference = std::fs::read(format!("{name}.ref")).unwrap();
        let split = reference.iter().position(|&b| b == b'\n').unwrap();
        let head = std::str::from_utf8(&reference[..split]).unwrap();
        let body = &reference[split + 1..];
        let fields: Vec<&str> = head.split(' ').collect();
        let dims: Vec<usize> = fields[..3].iter().map(|v| v.parse().unwrap()).collect();
        match fields[3] {
            "f32" => {
                let image = nrrd::decode_float(&bytes, &default_options()).unwrap();
                assert_eq!(
                    [image.width() as usize, image.height() as usize, image.channels()],
                    dims[..],
                    "{name}"
                );
                let want: Vec<f32> = body.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
                assert_eq!(image.data(), want, "{name}");
            }
            kind => {
                let image = common::decode(&bytes);
                assert_eq!(
                    [image.width() as usize, image.height() as usize, image.channels()],
                    dims[..],
                    "{name}"
                );
                if kind == "u8" {
                    assert_eq!(image.as_u8().unwrap(), body, "{name}");
                } else {
                    let want: Vec<u16> = body.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                    assert_eq!(image.as_u16().unwrap(), want, "{name}");
                }
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 11);
}

#[test]
fn nrrd_reads_byte_skip_minus_one_and_kinds() {
    let mut file = b"NRRD0005\ntype: uint8\ndimension: 3\nsizes: 2 3 1\nkinds: domain domain domain\nencoding: raw\nbyte skip: -1\n\njunk".to_vec();
    file.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    let image = common::decode(&file);
    assert_eq!((image.width(), image.height(), image.channels()), (2, 3, 1));
    assert_eq!(image.as_u8().unwrap(), [1, 2, 3, 4, 5, 6]);
    let file =
        b"NRRD0004\ntype: int8\ndimension: 2\nsizes: 3 1\nkinds: 3-color domain\nencoding: ascii\n\n-128, 0 127\n";
    let image = common::decode(file);
    assert_eq!((image.width(), image.height(), image.channels()), (1, 1, 3));
    assert_eq!(image.as_u8().unwrap(), [0, 128, 255]);
}
