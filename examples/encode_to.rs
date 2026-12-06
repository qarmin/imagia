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
        "webpf" => Encode::WebpFast,
        "jpegn" => Encode::Jpeg {
            quality: 80,
            subsampling: imgalifier::Subsampling::S420,
        },
        "jpego" => Encode::JpegOptimized {
            quality: 80,
            subsampling: imgalifier::Subsampling::S420,
        },
        "webpl" => Encode::WebpLossy { quality: 75 },
        "jls" => Encode::JpegLs,
        "j2kll" => Encode::Jpeg2000 { resolutions: 6, codeblock: 64 },
        "j2kll3" => Encode::Jpeg2000 { resolutions: 3, codeblock: 32 },
        "htj2k" => Encode::Htj2k { decompositions: 5, rpcl: false },
        "htj2kr" => Encode::Htj2k { decompositions: 3, rpcl: true },
        other if other.starts_with("jpegll") => Encode::JpegLossless { predictor: other[6..].parse().unwrap() },
        "jls7" => Encode::JpegLsNear { near: 7 },
        "jlss0" => Encode::JpegLsSample { near: 0 },
        "jlss3" => Encode::JpegLsSample { near: 3 },
        "jlsp3" => Encode::JpegLsSeparate { near: 3 },
        "jls3" => Encode::JpegLsNear { near: 3 },
        other if other.starts_with("jxlq") => Encode::JxlLossy { quality: other[4..].parse().unwrap() },
        other if other.starts_with("j2kq") => Encode::Jpeg2000Lossy { quality: other[4..].parse().unwrap(), resolutions: 6, codeblock: 64 },
        other => panic!("unknown format {other}"),
    };
    std::fs::write(&args[3], image.encode(how).unwrap()).unwrap();
}
