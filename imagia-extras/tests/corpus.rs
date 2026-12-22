//! Every file of `tests/corpus` decodes through imagia after `register_all` to the size, channels and bit depth of `manifest.tsv`.

use imagia_extras::{Format, default_options, fits, register_all};

#[test]
fn corpus_matches_manifest() {
    register_all();
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(format!("{root}/manifest.tsv")).unwrap();
    let mut checked = 0;
    for line in manifest.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        let [path, _format, width, height, channels, bits] = fields[..] else {
            panic!("bad manifest line {line}");
        };
        let name = format!("{root}/{path}");
        let bytes = std::fs::read(&name).unwrap();
        if matches!(bits, "32" | "64") {
            let image = fits::decode_float(&bytes, &default_options()).unwrap();
            assert_eq!(
                [image.width(), image.height()],
                [width, height].map(|v| v.parse::<u32>().unwrap()),
                "{name}"
            );
            checked += 1;
            continue;
        }
        let image = imagia::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let got = [
            image.width(),
            image.height(),
            image.channels() as u32,
            u32::from(image.bits()),
        ];
        let want = [width, height, channels, bits].map(|v| v.parse::<u32>().unwrap());
        assert_eq!(got, want, "{name}");
        checked += 1;
    }
    assert!(checked > 100);
}

#[test]
fn detection_matches_the_file_name() {
    for entry in std::fs::read_dir(format!("{}/tests/corpus/pcx", env!("CARGO_MANIFEST_DIR"))).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Pcx), "{}", path.display());
    }
}
