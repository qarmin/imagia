//! Encodes with the optimised or trellis JPEG encoder: `jpeg_probe <input> <quality> <output.jpg> [trellis|progressive|progressive-trellis]`.
#![allow(clippy::unwrap_used)]
use imagia::{Decode, Encode, Subsampling};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&a[1]).unwrap()).run().unwrap();
    let quality: u8 = a[2].parse().unwrap();
    let subsampling = Subsampling::S420;
    let how = match a.get(4).map(String::as_str) {
        Some("trellis") => Encode::JpegTrellis { quality, subsampling },
        Some("progressive") => Encode::JpegProgressive { quality, subsampling },
        Some("progressive-trellis") => Encode::JpegProgressiveTrellis { quality, subsampling },
        _ => Encode::JpegOptimized { quality, subsampling },
    };
    std::fs::write(&a[3], image.encode(how).unwrap()).unwrap();
}
