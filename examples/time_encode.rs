//! Best of 3 encode time and output size: `time_encode <image> <format> <threads>` (formats as in `encode_to`: webp, webpl, tiff, jxlqN, j2kqN).
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::time::Instant;

use imgalifier::{Decode, Encode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    let how = match args[2].as_str() {
        "webp" => Encode::Webp,
        "webpf" => Encode::WebpFast,
        "tiff" => Encode::Tiff,
        "j2k" => Encode::JPEG2000_DEFAULT,
        "jpegp" => Encode::JpegProgressive {
            quality: 90,
            subsampling: imgalifier::Subsampling::S420,
        },
        "webpl" => Encode::WebpLossy { quality: 75 },
        other if other.starts_with("jxlq") => Encode::JxlLossy {
            quality: other.strip_prefix("jxlq").unwrap().parse().unwrap(),
        },
        other if other.starts_with("j2kq") => Encode::Jpeg2000Lossy {
            quality: other.strip_prefix("j2kq").unwrap().parse().unwrap(),
            resolutions: 6,
            codeblock: 64,
        },
        other => panic!("unknown format {other}"),
    };
    let threads: usize = args[3].parse().unwrap();
    let (best, size) = (0..3)
        .map(|_| {
            let start = Instant::now();
            let bytes = image.encode_threaded(how, threads).unwrap();
            (start.elapsed(), bytes.len())
        })
        .min()
        .unwrap();
    println!("{} {} threads: {best:?}, {size} bytes", args[2], threads);
}
