#![no_main]

use imagia::Limits;
use imagia_extras::{Format, Options};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

// The first byte picks the format and the decoding mode so that the codec runs even when the signature is damaged.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((&selector, body)) = data.split_first() else {
        return;
    };
    let format = Format::ALL[usize::from(selector >> 2) % Format::ALL.len()];
    let options = Options { limits: LIMITS, threads: 1 + usize::from(selector & 1), strict: false, partial: selector & 2 != 0 };
    let _ = Format::detect(body);
    let _ = format.info(body, &options);
    let _ = format.decode_frames(body, &options);
    let _ = format.decode_float(body, &options);
    if let Ok(image) = format.decode(body, &options) {
        let _ = format.encode(&image);
    }
});
