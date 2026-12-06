//! Writes "width height channels bits" and the raw samples of a decoded file to stdout (used by scripts/compare_with_pil.py).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::io::Write;

use imgalifier::{Decode, Pixels};
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let image = Decode::new(&std::fs::read(path).unwrap()).run().unwrap();
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{} {} {} {}",
        image.width(),
        image.height(),
        image.channels(),
        image.bits()
    )
    .unwrap();
    match image.pixels() {
        Pixels::U8(v) => out.write_all(v).unwrap(),
        Pixels::U16(v) => out
            .write_all(&v.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>())
            .unwrap(),
    }
}
