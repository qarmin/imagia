#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imgalifier::fuzz_wiener_avx2(data);
});
