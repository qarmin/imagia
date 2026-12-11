#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imagia::fuzz_png_deflate(data);
});
