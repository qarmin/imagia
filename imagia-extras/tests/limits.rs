//! `Limits` reach the decoders of this crate: a picture beyond them is refused before its pixels are allocated.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use imagia::{Decode, Error, Limits};
use imagia_extras::Extras;

const TINY: Limits = Limits {
    max_side: 8,
    max_pixels: 64,
    max_bytes: 1 << 20,
};

#[test]
fn every_corpus_picture_larger_than_the_limits_is_refused() {
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(format!("{root}/manifest.tsv")).unwrap();
    let mut checked = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        let bytes = std::fs::read(format!("{root}/{path}")).unwrap();
        let result = Decode::new(&bytes).decoder(Arc::new(Extras)).limits(TINY).run();
        assert!(matches!(result, Err(Error::LimitExceeded { .. })), "{path}: {result:?}");
        checked += 1;
    }
    assert!(checked > 100);
}
