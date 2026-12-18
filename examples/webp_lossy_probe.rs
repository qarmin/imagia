//! Encodes with the lossy WebP encoder: `webp_lossy_probe <input> <quality> <output.webp>`.
#![allow(clippy::unwrap_used)]
use imagia::{Decode, Encode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    let out = image
        .encode(Encode::WebpLossy {
            quality: args[2].parse().unwrap(),
        })
        .unwrap();
    std::fs::write(&args[3], out).unwrap();
}
