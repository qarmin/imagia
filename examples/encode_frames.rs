//! Re-encodes every frame of an animation: `encode_frames <input> <gif|apng|webp|webpl|jxl> <output>`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use imgalifier::{Decode, Encode, encode_frames};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let frames = Decode::new(&std::fs::read(&args[1]).unwrap()).frames().unwrap();
    let how = match args[2].as_str() {
        "gif" => Encode::Gif,
        "apng" => Encode::Png,
        "webp" => Encode::Webp,
        "webpl" => Encode::WebpLossy { quality: 90 },
        "jxl" => Encode::Jxl,
        other => panic!("unknown format {other}"),
    };
    std::fs::write(&args[3], encode_frames(&frames, how, 0).unwrap()).unwrap();
}
