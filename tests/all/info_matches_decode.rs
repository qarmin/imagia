//! `info` answers what `decode` returns for every corpus file, whether it reads only the header or decodes.
#![allow(clippy::unwrap_used)]

use std::path::Path;

#[test]
fn info_equals_the_decoded_picture_for_the_whole_corpus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let manifest = std::fs::read_to_string(root.join("manifest.tsv")).unwrap();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for path in manifest.lines().skip(1).filter_map(|line| line.split('\t').next()) {
        let bytes = std::fs::read(root.join(path)).unwrap();
        let Ok(image) = imagia::decode(&bytes) else {
            continue;
        };
        let info = imagia::info(&bytes).unwrap();
        let header = (info.width, info.height, info.bits, info.channels, info.has_alpha());
        let decoded = (
            image.width(),
            image.height(),
            image.bits(),
            image.channels(),
            image.color().has_alpha(),
        );
        if header != decoded {
            wrong.push(format!("{path}: info {header:?}, decoded {decoded:?}"));
        }
        checked += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(checked > 900, "{checked} files");
}
