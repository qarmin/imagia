//! Re-encodes every frame of an animation: `encode_frames <input> <gif|apng|webp|webpl|jxl|jxlwp|jxll|avif> <output>`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use imagia::{Decode, Encode, encode_frames};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let frames = Decode::new(&std::fs::read(&args[1]).unwrap()).frames().unwrap();
    let how = match args[2].as_str() {
        "gif" => Encode::Gif,
        "apng" => Encode::Png,
        "webp" => Encode::Webp,
        "webpl" => Encode::WebpLossy { quality: 90 },
        "jxl" => Encode::Jxl,
        "jxlwp" => Encode::JxlLosslessWp,
        "jxll" => Encode::JxlLossy { quality: 90 },
        "avif" => Encode::Avif {
            quality: 75,
            speed: 6,
            alpha_quality: 90,
            bits: 8,
        },
        other => panic!("unknown format {other}"),
    };
    std::fs::write(&args[3], encode_frames(&frames, how, 0).unwrap()).unwrap();
}
