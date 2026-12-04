//! For every frame of an animation writes "delay_ms width height" and the raw RGBA bytes to stdout (used by scripts/compare_frames.py).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::io::Write;

use imgalifier::{ColorType, Decode};

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let frames = Decode::new(&std::fs::read(path).unwrap()).frames().unwrap();
    let mut out = std::io::stdout().lock();
    for frame in frames {
        let rgba = frame.image.to_color(ColorType::Rgba);
        writeln!(out, "{} {} {}", frame.delay_ms, rgba.width(), rgba.height()).unwrap();
        out.write_all(rgba.as_u8().unwrap()).unwrap();
    }
}
