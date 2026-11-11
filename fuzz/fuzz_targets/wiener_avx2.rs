#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imgalifier_avif::fuzz_wiener_avx2(data);
});
