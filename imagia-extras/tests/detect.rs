//! Every corpus file is detected as the format of its directory, and files of imagia's own formats are not claimed.
#![allow(clippy::unwrap_used)]

use imagia_extras::Format;

fn format_of_directory(name: &str) -> Option<Format> {
    Format::ALL
        .iter()
        .copied()
        .find(|f| format!("{f:?}").to_ascii_lowercase() == name)
}

#[test]
fn corpus_files_are_detected_as_their_directory() {
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for dir in std::fs::read_dir(&root).unwrap() {
        let dir = dir.unwrap().path();
        let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
        let Some(expected) = format_of_directory(&name) else {
            continue;
        };
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !expected.extensions().contains(&extension.as_str()) && !matches!(extension.as_str(), "ktx2" | "pic") {
                continue;
            }
            let expected = match extension.as_str() {
                "ktx2" => Format::Ktx,
                "pic" => Format::Softimage,
                _ => expected,
            };
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(Format::detect(&bytes), Some(expected), "{}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked} files");
}

#[test]
fn extensions_map_back_to_their_format() {
    for &format in Format::ALL {
        for extension in format.extensions() {
            let found = Format::from_extension(extension).unwrap();
            assert!(found.extensions().contains(extension), "{extension}");
        }
    }
    assert_eq!(Format::from_extension(".PCX"), Some(Format::Pcx));
    assert_eq!(Format::from_extension("png"), None);
}
