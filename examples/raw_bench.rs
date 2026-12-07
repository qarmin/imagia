//! Times the own raw decoder on files: `raw_bench file...` prints, per file, the best of five runs of `decode_mosaic`
//! and of `develop` (linear) in milliseconds, the size and time of the embedded preview (`raw_preview`) and what
//! `metadata` finds. Writes nothing. Compare with `libraw_dump --time` from
//! `scripts/libraw_dump.c`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::time::Instant;

use imgalifier::raw::{self, Tone};
use imgalifier::{Decode, Format, RawBackend};

fn best_of<T>(runs: usize, mut f: impl FnMut() -> T) -> (f64, T) {
    let mut best = f64::MAX;
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        let value = f();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        last = Some(value);
    }
    (best, last.unwrap())
}

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("read file");
        let name = std::path::Path::new(&path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let (decode_ms, mosaic) = best_of(5, || raw::decode_mosaic(&bytes));
        let (preview_ms, preview) = best_of(3, || {
            Decode::new(&bytes)
                .format(Format::Raw)
                .raw_backend(RawBackend::Own)
                .raw_preview(true)
                .run()
        });
        let mut preview = match preview {
            Ok(image) => format!("preview {}x{} {preview_ms:.1} ms", image.width(), image.height()),
            Err(e) => format!("preview error {e}"),
        };
        if let Ok(meta) = imgalifier::metadata(&bytes) {
            let exif = meta.exif.as_ref().map_or(0, Vec::len);
            preview.push_str(&format!("\texif {exif} bytes, orientation {:?}", meta.orientation));
        }
        match mosaic {
            Ok(m) => {
                let (develop_ms, _) = best_of(3, || m.develop(Tone::Linear));
                println!(
                    "{name}\tdecode {decode_ms:.1} ms\tdevelop {develop_ms:.1} ms\t{}x{}\t{preview}",
                    m.width, m.height
                );
            }
            Err(e) => println!("{name}\terror {e}\t{preview}"),
        }
    }
}
