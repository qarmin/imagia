//! Writes the float decode of a file for comparing with other tools: `dump_float <input> <output>`, a text line
//! `width height channels` and then the samples as little-endian `f32`.
#![allow(clippy::unwrap_used)]
use std::io::Write as _;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = imgalifier::decode_float(&std::fs::read(&args[1]).unwrap()).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap());
    writeln!(out, "{} {} {}", image.width(), image.height(), image.channels()).unwrap();
    for v in image.data() {
        out.write_all(&v.to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}
