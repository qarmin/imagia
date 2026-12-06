#![no_main]

use imgalifier::{Decode, Limits};

const LIMITS: Limits = Limits { max_side: 2048, max_pixels: 1 << 21, max_bytes: 1 << 26 };
const MAX_FRAMES: usize = 64;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    if imgalifier::Format::detect(data) == Some(imgalifier::Format::Raw) {
        return;
    }
    if let Ok(frames) = Decode::new(data).limits(LIMITS).frame_iter() {
        for frame in frames.take(MAX_FRAMES) {
            if frame.is_err() {
                break;
            }
        }
    }
});
