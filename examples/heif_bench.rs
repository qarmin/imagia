//! Times (best of 3) decode_heic over the given files and prints an FNV-1a hash of the pixels: bench <files...>

#![expect(clippy::print_stdout, reason = "developer tool")]

use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut best = std::time::Duration::MAX;
        let mut r = imgalifier::codecs::heif::decode_heic(&data);
        for _ in 0..3 {
            let t = Instant::now();
            r = imgalifier::codecs::heif::decode_heic(&data);
            best = best.min(t.elapsed());
        }
        let dt = best;
        match r {
            Ok(img) => println!(
                "{:>8.1} ms {:>5.1} MP/s {}x{} {:016x} {}",
                dt.as_secs_f64() * 1e3,
                f64::from(img.width) * f64::from(img.height) / 1e6 / dt.as_secs_f64(),
                img.width,
                img.height,
                img.data
                    .iter()
                    .fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b))
                        .wrapping_mul(0x100_0000_01b3)),
                path
            ),
            Err(e) => println!("error {e} {path}"),
        }
    }
}
