#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imagia::fuzz_j2k_own(data);
});
