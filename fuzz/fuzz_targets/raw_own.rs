#![no_main]

use imgalifier::raw::{self, Tone};
use imgalifier::{Decode, Format, Limits, RawBackend};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

// The clean-room raw decoder must never panic or allocate beyond the limits, whatever the TIFF structure says.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    if let Ok(mosaic) = raw::decode_mosaic_limited(data, LIMITS) {
        let _ = mosaic.develop(Tone::Linear);
    }
    let _ = Decode::new(data).format(Format::Raw).raw_backend(RawBackend::Own).limits(LIMITS).threads(2).run();
    let _ = Decode::new(data).format(Format::Raw).raw_backend(RawBackend::Own).limits(LIMITS).raw_preview(true).orient(true).run();
});
