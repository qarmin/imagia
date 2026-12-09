#![no_main]

use imgalifier::{Decode, Format, Limits};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };


// The first byte picks the decoder so that the codec runs even when the signature is damaged.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((&selector, body)) = data.split_first() else {
        return;
    };
    let formats: Vec<Format> = Format::enabled().collect();
    let format = formats[selector as usize % formats.len()];
    let _ = Decode::new(body).format(format).limits(LIMITS).run();
    let _ = Decode::new(body).format(format).limits(LIMITS).partial(true).threads(2).run();
});
