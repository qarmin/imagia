#![no_main]

use imagia::{Decode, Limits};

// Small limits keep every input fast and below the fuzzer's RSS cap.
const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    // covered by the raw_own target
    if imagia::Format::detect(data) == Some(imagia::Format::Raw) {
        return;
    }
    let _ = Decode::new(data).limits(LIMITS).run();
    let _ = Decode::new(data).limits(LIMITS).partial(true).run();
    let _ = imagia::metadata(data);
    let _ = Decode::new(data).limits(LIMITS).frames();
});
