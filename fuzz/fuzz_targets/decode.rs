#![no_main]

use imgalifier::{Decode, Limits};

// Small limits keep every input fast and below the fuzzer's RSS cap.
const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = Decode::new(data).limits(LIMITS).run();
    let _ = imgalifier::metadata(data);
    let _ = Decode::new(data).limits(LIMITS).frames();
});
