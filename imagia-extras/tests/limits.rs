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

#[cfg(feature = "mat")]
#[test]
fn a_compressed_mat_element_is_not_unpacked_past_the_limits() {
    const HEADER: usize = 128;
    const MI_COMPRESSED: u32 = 15;
    let dot = imagia::Image::from_u8(1, 1, imagia::ColorType::Gray, vec![77]).unwrap();
    let plain = imagia_extras::Format::Mat.encode(&dot).unwrap();
    let with_trailing = |zeros: usize| {
        let element = [&plain[HEADER..], &vec![0; zeros]].concat();
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&element, 6);
        let mut file = plain[..HEADER].to_vec();
        file.extend_from_slice(&MI_COMPRESSED.to_le_bytes());
        file.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        file.extend_from_slice(&packed);
        file
    };
    let decode = |file: &[u8], limits| Decode::new(file).decoder(Arc::new(Extras)).limits(limits).run();
    let bomb = with_trailing(4 << 20);
    assert_eq!(decode(&with_trailing(0), TINY).unwrap(), dot);
    assert_eq!(decode(&bomb, Limits::default()).unwrap(), dot);
    decode(&bomb, TINY).unwrap_err();
}
