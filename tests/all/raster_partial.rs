//! `Decode::partial` of QOI, farbfeld, binary PNM, TGA, DDS and PSD files cut at three quarters: the picture keeps its size and the part that was read.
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
    ("tests/corpus/pnm", &["ppm", "pgm", "pbm", "pam"], Format::Pnm),
    ("tests/corpus/tga", &["tga"], Format::Tga),
    ("tests/corpus/dds", &["dds"], Format::Dds),
    ("tests/corpus/psd", &["psd"], Format::Psd),
];

fn is_ascii_pnm(name: &str) -> bool {
    name.contains("ascii")
}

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
            if !extensions.contains(&extension.as_str()) || is_ascii_pnm(&name) || name.contains("cmyk") {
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
