//! Re-encodes a decoded file: `encode_to <input> <format> <output>` (miff, icns, pgx, hdr, exr, gif, ...).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr, clippy::string_slice)]
use imagia::{Decode, Encode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    let how = match args[2].as_str() {
        "avif" => Encode::Avif {
            quality: 75,
            speed: 6,
            alpha_quality: 90,
            bits: 8,
        },
        "icns" => Encode::Icns,
        "hdr" => Encode::Hdr,
        "exr" => Encode::Exr,
        "gif" => Encode::Gif,
        "webp" => Encode::Webp,
        "webpf" => Encode::WebpFast,
        "jpegn" => Encode::Jpeg {
            quality: 80,
            subsampling: imagia::Subsampling::S420,
        },
        "jpego" => Encode::JpegOptimized {
            quality: 80,
            subsampling: imagia::Subsampling::S420,
        },
        "webpl" => Encode::WebpLossy { quality: 75 },
        "rle" => Encode::Rle,
        "dpx" => Encode::Dpx,
        other if other.starts_with("jxlcicp") => {
            let (primaries, transfer) = other[7..].split_once('_').unwrap();
            Encode::JxlCicp {
                primaries: primaries.parse().unwrap(),
                transfer: transfer.parse().unwrap(),
            }
        }
        other if other.starts_with("jx") && !other.starts_with("jxl") => {
            // jx<kind><subsampling 4|2|0>: a arithmetic, A arithmetic progressive, p progressive, r restart 7, R arithmetic restart 7, P progressive restart 7, c conditioned
            let b = other.as_bytes();
            let (quality, subsampling) = (
                85,
                match b[3] {
                    b'4' => imagia::Subsampling::S444,
                    b'2' => imagia::Subsampling::S422,
                    _ => imagia::Subsampling::S420,
                },
            );
            match b[2] {
                b'a' => Encode::JpegArithmetic { quality, subsampling },
                b'A' => Encode::JpegArithmeticProgressive { quality, subsampling },
                b'p' => Encode::JpegProgressive { quality, subsampling },
                b'r' => Encode::JpegRestart {
                    quality,
                    subsampling,
                    interval: 7,
                    optimize: true,
                },
                b'R' => Encode::JpegArithmeticRestart {
                    quality,
                    subsampling,
                    interval: 7,
                    progressive: false,
                },
                b'P' => Encode::JpegProgressiveRestart {
                    quality,
                    subsampling,
                    interval: 7,
                },
                b'c' => Encode::JpegArithmeticConditioned {
                    quality,
                    subsampling,
                    dc_l: 1,
                    dc_u: 3,
                    ac_kx: 8,
                    chroma: Some((0, 2, 12)),
                    progressive: false,
                },
                _ => panic!("unknown jpeg kind"),
            }
        }
        "jpeg12" => Encode::Jpeg12 {
            quality: 85,
            subsampling: imagia::Subsampling::S444,
        },
        "jls" => Encode::JpegLs,
        "j2kll" => Encode::Jpeg2000 {
            resolutions: 6,
            codeblock: 64,
        },
        "j2kll3" => Encode::Jpeg2000 {
            resolutions: 3,
            codeblock: 32,
        },
        "htj2k" => Encode::Htj2k {
            decompositions: 5,
            rpcl: false,
        },
        "htj2kr" => Encode::Htj2k {
            decompositions: 3,
            rpcl: true,
        },
        other if other.starts_with("jpegll") => Encode::JpegLossless {
            predictor: other[6..].parse().unwrap(),
        },
        "jls7" => Encode::JpegLsNear { near: 7 },
        other if other.starts_with("jlshp") => Encode::JpegLsHp {
            near: 0,
            transform: other[5..].parse().unwrap(),
        },
        other if other.starts_with("jlsr") => Encode::JpegLsRestart {
            near: 0,
            rows: other[4..].parse().unwrap(),
        },
        "jxl" => Encode::Jxl,
        "png" => Encode::Png,
        "png4" => Encode::PngWith {
            level: 4,
            filter: imagia::PngFilter::Adaptive,
        },
        "png1" => Encode::PngWith {
            level: 1,
            filter: imagia::PngFilter::Adaptive,
        },
        "png10none" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::None,
        },
        "png10sub" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Sub,
        },
        "png10up" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Up,
        },
        "png10average" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Average,
        },
        "png10paeth" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Paeth,
        },
        "png11" => Encode::PngWith {
            level: 11,
            filter: imagia::PngFilter::Adaptive,
        },
        "png11up" => Encode::PngWith {
            level: 11,
            filter: imagia::PngFilter::Up,
        },
        "png10" => Encode::PngWith {
            level: 10,
            filter: imagia::PngFilter::Adaptive,
        },
        "jxlwp" => Encode::JxlLosslessWp,
        "jlss0" => Encode::JpegLsSample { near: 0 },
        "jlss3" => Encode::JpegLsSample { near: 3 },
        "jlsp3" => Encode::JpegLsSeparate { near: 3 },
        "jls3" => Encode::JpegLsNear { near: 3 },
        other if other.starts_with("jxlq") => Encode::JxlLossy {
            quality: other[4..].parse().unwrap(),
        },
        other if other.starts_with("htj2kq") => Encode::Htj2kLossy {
            quality: other[6..].parse().unwrap(),
            decompositions: 5,
        },
        other if other.starts_with("j2kq") => Encode::Jpeg2000Lossy {
            quality: other[4..].parse().unwrap(),
            resolutions: 6,
            codeblock: 64,
        },
        other => panic!("unknown format {other}"),
    };
    std::fs::write(&args[3], image.encode(how).unwrap()).unwrap();
}
