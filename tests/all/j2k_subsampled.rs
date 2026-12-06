//! Three components with subsampled chroma are read as sYCC, as `opj_decompress` does (the references are its output).
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::decode;

fn check(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let image =
        decode(&std::fs::read(root.join(format!("corpus/jpeg2000/src00-64x48-opj-subsampled-{name}.j2k"))).unwrap())
            .unwrap();
    let expected = std::fs::read(root.join(format!("data/j2k_subsampled/{name}-64x48.rgb"))).unwrap();
    assert_eq!(image.as_u8().unwrap(), expected.as_slice());
}

#[test]
fn subsampled_420_is_sycc() {
    check("420");
}

#[test]
fn subsampled_422_is_sycc() {
    check("422");
}
