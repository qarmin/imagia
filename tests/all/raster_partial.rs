//! `Decode::partial` of QOI, farbfeld, PNM (ASCII, binary, PFM), TGA, DDS and PSD files cut at three quarters: the picture keeps its size and the part that was read.
#![cfg(all(
    feature = "qoi",
    feature = "farbfeld",
    feature = "pnm",
    feature = "tga",
    feature = "dds",
    feature = "psd"
))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imgalifier::{Decode, Format};

const DIRS: [(&str, &[&str], Format); 6] = [
    ("tests/corpus/qoi", &["qoi"], Format::Qoi),
    ("tests/corpus/farbfeld", &["ff"], Format::Farbfeld),
    ("tests/corpus/pnm", &["ppm", "pgm", "pbm", "pam", "pfm"], Format::Pnm),
    ("tests/corpus/tga", &["tga"], Format::Tga),
    ("tests/corpus/dds", &["dds"], Format::Dds),
    ("tests/corpus/psd", &["psd"], Format::Psd),
];

#[test]
fn cut_files_keep_the_part_that_was_read() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut problems = Vec::new();
    let mut files = 0;
    for (dir, extensions, format) in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let extension = path.extension().unwrap().to_string_lossy().to_lowercase();
            if !extensions.contains(&extension.as_str()) || name.contains("cmyk") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let Ok(whole) = Decode::new(&bytes).run() else { continue };
            let cut = &bytes[..bytes.len() * 3 / 4];
            let Ok(partial) = Decode::new(cut).format(format).partial(true).run() else {
                problems.push(format!("{name}: partial decode failed"));
                continue;
            };
            files += 1;
            if (partial.width(), partial.height()) != (whole.width(), whole.height()) {
                problems.push(format!("{name}: size changed"));
                continue;
            }
            let (a, b) = (whole.samples_u16(), partial.samples_u16());
            let equal = a.iter().zip(b.iter()).filter(|(x, y)| x == y).count();
            if equal * 5 < a.len() * 2 {
                problems.push(format!("{name}: only {equal} of {} samples kept", a.len()));
            }
            if Decode::new(cut).format(format).run().is_ok() && !name.contains("pam") && !name.contains("cubemap") {
                problems.push(format!("{name}: the strict decode accepted a cut file"));
            }
        }
    }
    assert!(files > 20, "only {files} files checked");
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn psd_with_damaged_section_lengths_is_found_at_the_image_data() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for entry in std::fs::read_dir(root.join("tests/corpus/psd")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.extension().is_none_or(|e| e != "psd") || name.contains("cmyk") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let Ok(whole) = Decode::new(&bytes).run() else { continue };
        let mode_len = u32::from_be_bytes(bytes[26..30].try_into().unwrap()) as usize;
        let resources_at = 30 + mode_len;
        let mut damaged = bytes;
        damaged[resources_at..resources_at + 4].copy_from_slice(&0x7FFF_FFF0u32.to_be_bytes());
        assert!(
            Decode::new(&damaged).run().is_err(),
            "{name}: strict accepted the damaged file"
        );
        let Ok(partial) = Decode::new(&damaged).format(Format::Psd).partial(true).run() else {
            panic!("{name}: partial failed");
        };
        assert_eq!(partial.samples_u16(), whole.samples_u16(), "{name}");
        checked += 1;
    }
    assert!(checked > 3, "only {checked} files checked");
}
