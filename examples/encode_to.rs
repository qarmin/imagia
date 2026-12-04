//! Re-encodes a decoded file: `encode_to <input> <format> <output>` (miff, icns, pgx, hdr, exr or gif).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]
use imgalifier::{Decode, Encode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    let how = match args[2].as_str() {
        "miff" => Encode::Miff,
        "icns" => Encode::Icns,
        "pgx" => Encode::Pgx,
        "hdr" => Encode::Hdr,
        "exr" => Encode::Exr,
        "gif" => Encode::Gif,
        "webp" => Encode::Webp,
        "webpl" => Encode::WebpLossy { quality: 75 },
        "jls" => Encode::JpegLs,
        "jls3" => Encode::JpegLsNear { near: 3 },
        other => panic!("unknown format {other}"),
    };
    std::fs::write(&args[3], image.encode(how).unwrap()).unwrap();
}
