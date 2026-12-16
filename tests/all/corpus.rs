//! Decodes every file of `tests/corpus` (made by `scripts/make_corpus.py`) and checks the size against `manifest.tsv`.
//! Files of formats that imagia does not decode yet, or whose feature is off, are skipped. Variants that the
//! decoders cannot handle yet are listed with a reason in `tests/corpus_known_failures.tsv`; a listed file that starts to decode
//! fails the test so the list only shrinks. `IMAGIA_CORPUS_REPORT=file` writes one line per file.
#![cfg(all(feature = "common", feature = "professional", feature = "raw"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::{
    collections::HashMap,
    fmt::Write as _,
    path::{Path, PathBuf},
};

use imagia::{Decode, Error, Format};

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn known_failures() -> HashMap<String, String> {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_known_failures.tsv"))
        .unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| l.split_once('\t'))
        .map(|(path, why)| (path.to_owned(), why.to_owned()))
        .collect()
}

#[test]
fn corpus_decodes() {
    let Ok(manifest) = std::fs::read_to_string(corpus_dir().join("manifest.tsv")) else {
        eprintln!("tests/corpus is not part of the published crate, skipping");
        return;
    };
    let known = known_failures();
    let mut report = String::new();
    let mut problems = Vec::new();
    let mut decoded = 0;
    for line in manifest.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let [path, _folder, width, height, channels, bits] = cols[..] else {
            panic!("bad manifest line: {line}");
        };
        let bytes = std::fs::read(corpus_dir().join(path)).unwrap();
        let outcome = match Format::detect(&bytes) {
            None => Err("not recognised".to_owned()),
            Some(_) => match Decode::new(&bytes).run() {
                Ok(image)
                    if (image.width().to_string(), image.height().to_string()) != (width.into(), height.into()) =>
                {
                    Err(format!(
                        "size {}x{} instead of {width}x{height}",
                        image.width(),
                        image.height()
                    ))
                }
                Ok(image) if image.channels().to_string() != channels => {
                    Err(format!("{} channels instead of {channels}", image.channels()))
                }
                Ok(image) if image.bits().to_string() != bits => {
                    Err(format!("{}-bit instead of {bits}-bit", image.bits()))
                }
                Ok(_) => Ok(()),
                Err(Error::FeatureDisabled { .. }) => Err("feature off".to_owned()),
                Err(e) => Err(e.to_string()),
            },
        };
        let status = match (&outcome, known.get(path)) {
            (Ok(()), None) => {
                decoded += 1;
                "ok".to_owned()
            }
            (Ok(()), Some(_)) => {
                problems.push(format!(
                    "{path} decodes now, remove it from tests/corpus_known_failures.tsv"
                ));
                "fixed".to_owned()
            }
            (Err(why), Some(_)) => format!("known: {why}"),
            (Err(why), None) if why == "not recognised" => format!("skipped: {why}"),
            (Err(why), None) => {
                problems.push(format!("{path}: {why}"));
                format!("FAIL: {why}")
            }
        };
        writeln!(report, "{path}\t{status}").unwrap();
    }
    if let Ok(target) = std::env::var("IMAGIA_CORPUS_REPORT") {
        std::fs::write(target, &report).unwrap();
    }
    eprintln!("{decoded} corpus files decoded");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
