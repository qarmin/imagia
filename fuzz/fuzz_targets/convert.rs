#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    imgalifier::codecs::heif::check_fast_path(data);
});
