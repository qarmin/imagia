#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imagia::fuzz_hevc_inter_avx2(data);
});
