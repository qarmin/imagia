#![no_main]

use imagia::{Decode, FillMode, Limits, Verdict};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    // covered by the raw_own target
    if imagia::Format::detect(data) == Some(imagia::Format::Raw) {
        return;
    }
    let report = Decode::new(data).limits(LIMITS).run_report();
    if let Some(extent) = report.extent {
        assert!(extent.valid_rows <= extent.total_rows, "{extent:?}");
    }
    if report.verdict == Verdict::Lost {
        assert!(report.image.is_none());
    }
    let Ok(fixed) = Decode::new(data).limits(LIMITS).repair(FillMode::Gray) else {
        return;
    };
    if fixed.encoder.is_some() {
        Decode::new(&fixed.bytes)
            .limits(LIMITS)
            .run()
            .expect("a repaired file decodes");
    }
});
