//! Times the own raw decoder on files: `raw_bench [--threads N] file...` prints, per file, the best of five runs of
//! `decode_mosaic` and of `develop` (linear) in milliseconds. Writes nothing. Compare with `libraw_dump --time` from
//! `scripts/libraw_dump.c`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use imgalifier::raw::{self, Tone};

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
        let name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        let (decode_ms, mosaic) = best_of(5, || raw::decode_mosaic(&bytes));
        match mosaic {
            Ok(m) => {
                let (develop_ms, _) = best_of(3, || m.develop(Tone::Linear));
                println!("{name}\tdecode {decode_ms:.1} ms\tdevelop {develop_ms:.1} ms\t{}x{}", m.width, m.height);
            }
            Err(e) => println!("{name}\terror {e}"),
        }
    }
}
