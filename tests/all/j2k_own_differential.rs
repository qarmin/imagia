//! Differential test: the own JPEG 2000 decoder (through `decode`) against openjp2 on the corpus.
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imgalifier::{Image, decode};

use crate::j2k_reference;

fn samples(image: &Image) -> Vec<i32> {
    match (image.as_u8(), image.as_u16()) {
        (Some(v), _) => v.iter().map(|&x| i32::from(x)).collect(),
        (_, Some(v)) => v.iter().map(|&x| i32::from(x)).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn own_decoder_matches_openjp2_on_the_corpus() {
    let mut exact = 0;
    let mut problems = Vec::new();
    // float lifting order differs from openjp2, which moves a few samples across a rounding tie
    let mut off_by_one = Vec::new();
    let mut entries: Vec<_> =
        std::fs::read_dir(std::env::var("IMGALIFIER_DIFF_DIR").unwrap_or_else(|_| "tests/corpus/jpeg2000".into()))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
    entries.sort();
    for path in entries {
        let bytes = std::fs::read(&path).unwrap();
        let Ok(reference) = j2k_reference::decode(&bytes) else {
            continue;
        };
        match decode(&bytes) {
            Ok(image) if image == reference => exact += 1,
            Ok(image) => {
                let (a, b) = (samples(&image), samples(&reference));
                let worst = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).max().unwrap_or(-1);
                let shape =
                    (image.width(), image.height(), a.len()) == (reference.width(), reference.height(), b.len());
                if worst <= 1 && shape {
                    off_by_one.push(path.display().to_string());
                } else {
                    problems.push(format!(
                        "{}: max difference {worst}, same shape {shape}",
                        path.display()
                    ));
                }
            }
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    for line in &problems {
        eprintln!("{line}");
    }
    eprintln!(
        "exact: {exact}, off by one: {}, differing: {}",
        off_by_one.len(),
        problems.len()
    );
    assert!(off_by_one.iter().all(|p| !p.contains("lossless")), "{off_by_one:?}");
    assert!(problems.is_empty(), "{} files differ", problems.len());
}
