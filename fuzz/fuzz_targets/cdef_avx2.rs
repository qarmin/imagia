#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imgalifier::fuzz_cdef_avx2(data);
});
