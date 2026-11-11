#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imgalifier_heif::check_fast_path(data);
});
