#![no_main]

use imagia::{Decode, Format, Limits, Scale};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).run();
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).render_size(64, 64).run();
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).scale(Scale::Quarter).run();
});
