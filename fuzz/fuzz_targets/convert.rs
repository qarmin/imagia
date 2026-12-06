#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imagia::codecs::heif::check_fast_path(data);
});
