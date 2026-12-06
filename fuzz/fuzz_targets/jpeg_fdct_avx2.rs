#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imagia::fuzz_jpeg_fdct_avx2(data);
});
