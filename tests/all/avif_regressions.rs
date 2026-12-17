//! Inputs found by fuzzing; each must return (an error) promptly instead of hanging or panicking. The files are
//! derived from third-party samples and are not part of the published crate (see `LICENSE_THIRD_PARTY`, "Test data"), so the tests
//! skip themselves when they are missing.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use imagia::codecs::avif::decode_avif;

fn assert_prompt_error(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/avif_fixtures")
        .join(format!("{name}.avif"));
    let Ok(data) = std::fs::read(&path) else {
        return;
    };
    let start = Instant::now();
    let result = decode_avif(&data);
    assert!(start.elapsed() < Duration::from_secs(60), "{name} took too long");
    assert!(result.is_err(), "{name} unexpectedly decoded");
}

#[test]
fn av1_stream_without_a_picture_does_not_spin() {
    assert_prompt_error("hang_no_picture");
}

#[test]
fn empty_av1_item_is_rejected_before_reaching_the_decoder() {
    assert_prompt_error("empty_av1_item");
}
