//! JPEG-LS speed per image: `time_ls <image>...`; prints MP/s of encoding and decoding (best of 3) and the compression ratio.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use std::time::Instant;

use imgalifier::{Decode, Encode};

fn best<T>(mut f: impl FnMut() -> T) -> (std::time::Duration, T) {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let v = f();
            (start.elapsed(), v)
        })
        .min_by_key(|(d, _)| *d)
        .unwrap()
}

fn main() {
    let (mut enc_total, mut dec_total, mut mp_total) = (0.0, 0.0, 0.0);
    for path in std::env::args().skip(1) {
        let image = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
        let mp = f64::from(image.width()) * f64::from(image.height()) / 1e6;
        let (enc, bytes) = best(|| image.encode_threaded(Encode::JpegLs, 1).unwrap());
        let (dec, _) = best(|| Decode::new(&bytes).threads(1).run().unwrap());
        println!(
            "{path}: {}x{} c{} b{} enc {:.1} MP/s dec {:.1} MP/s ratio {:.3}",
            image.width(),
            image.height(),
            image.channels(),
            image.bits(),
            mp / enc.as_secs_f64(),
            mp / dec.as_secs_f64(),
            image.native_len() as f64 / bytes.len() as f64
        );
        enc_total += enc.as_secs_f64();
        dec_total += dec.as_secs_f64();
        mp_total += mp;
    }
    println!(
        "TOTAL enc {:.1} MP/s dec {:.1} MP/s",
        mp_total / enc_total,
        mp_total / dec_total
    );
}
