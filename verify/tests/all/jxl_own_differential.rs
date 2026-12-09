//! Differential test: the own JPEG XL decoder against jxl-oxide (through `decode`) on the corpus.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imgalifier::{Image, decode};

use crate::jxl_reference;

fn samples(image: &Image) -> Vec<i32> {
    match (image.as_u8(), image.as_u16()) {
        (Some(v), _) => v.iter().map(|&x| i32::from(x)).collect(),
        (_, Some(v)) => v.iter().map(|&x| i32::from(x)).collect(),
        _ => Vec::new(),
    }
}

/// Largest per-sample difference and the number of differing samples, or `None` when the shapes differ.
fn compare(a: &Image, b: &Image) -> Option<(i32, usize)> {
    let (x, y) = (samples(a), samples(b));
    if (a.width(), a.height(), x.len()) != (b.width(), b.height(), y.len()) {
        return None;
    }
    let worst = x.iter().zip(&y).map(|(p, q)| (p - q).abs()).max().unwrap_or(0);
    Some((worst, x.iter().zip(&y).filter(|(p, q)| p != q).count()))
}

/// 8-bit files may differ by rounding, 16-bit ones by the same relative amount.
fn tolerance(image: &Image) -> i32 {
    if image.as_u16().is_some() { 16 } else { 2 }
}

/// Against libjxl the steep PQ curve near black moves a few 16-bit steps more.
fn djxl_tolerance(image: &Image) -> i32 {
    if image.as_u16().is_some() { 32 } else { 2 }
}

/// The picture libjxl (`djxl`) writes for a file, when the tool is installed: the second opinion where jxl-oxide differs from libjxl.
fn djxl_reference(path: &std::path::Path) -> Option<Image> {
    let out = crate::repo_root()
        .join("tmp/test_out/jxl_diff")
        .join(format!("{}.png", path.file_stem()?.to_string_lossy()));
    std::fs::create_dir_all(out.parent()?).ok()?;
    let status = std::process::Command::new("djxl")
        .arg(path)
        .arg(&out)
        .arg("--quiet")
        .status()
        .ok()?;
    let image = decode(&std::fs::read(&out).ok()?).ok();
    let _ = std::fs::remove_file(&out);
    status.success().then_some(image).flatten()
}

#[test]
fn own_decoder_matches_jxl_oxide_on_the_corpus() {
    let mut exact = 0;
    let mut problems = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(
        std::env::var_os("IMGALIFIER_DIFF_DIR").map_or_else(|| crate::repo_root().join("tests/corpus/jxl"), Into::into),
    )
    .unwrap()
    .map(|e| e.unwrap().path())
    .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&path).unwrap();
        let Ok(reference) = jxl_reference::decode(&bytes) else {
            continue;
        };
        let lossless = name.contains("lossless") && !name.contains("jpeg");
        match decode(&bytes) {
            Ok(image) => match compare(&image, &reference) {
                Some((0, _)) => exact += 1,
                Some((worst, count)) if !lossless && worst <= tolerance(&image) => {
                    eprintln!("{name}: within tolerance, max {worst}, {count} samples");
                }
                other => match djxl_reference(&path).and_then(|r| compare(&image, &r)) {
                    Some((worst, _)) if worst <= djxl_tolerance(&image) => {
                        eprintln!("{name}: matches libjxl (djxl), jxl-oxide differs ({other:?})");
                    }
                    _ => problems.push(match other {
                        Some((worst, count)) => format!("{name}: max difference {worst}, {count} samples differ"),
                        None => format!("{name}: shape differs"),
                    }),
                },
            },
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    for line in &problems {
        eprintln!("{line}");
    }
    eprintln!("exact: {exact}, differing: {}", problems.len());
    assert!(problems.is_empty(), "{} files differ", problems.len());
}

#[test]
fn own_decoder_frames_match_jxl_oxide_on_the_corpus() {
    let mut entries: Vec<_> = std::fs::read_dir(
        std::env::var_os("IMGALIFIER_DIFF_DIR").map_or_else(|| crate::repo_root().join("tests/corpus/jxl"), Into::into),
    )
    .unwrap()
    .map(|e| e.unwrap().path())
    .collect();
    entries.sort();
    let mut checked = 0;
    let mut problems = Vec::new();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&path).unwrap();
        let Ok(reference) = jxl_reference::decode_frames(&bytes) else {
            continue;
        };
        let own = match imgalifier::Decode::new(&bytes).frames() {
            Ok(own) => own,
            Err(e) => {
                problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        if own.len() != reference.len() {
            problems.push(format!("{name}: {} frames, reference {}", own.len(), reference.len()));
            continue;
        }
        for (index, (a, (b_image, b_delay))) in own.iter().zip(&reference).enumerate() {
            if a.delay_ms != *b_delay {
                problems.push(format!(
                    "{name}: delay of frame {index}: {} against {}",
                    a.delay_ms, b_delay
                ));
            }
            match compare(&a.image, b_image) {
                Some((worst, _)) if worst <= tolerance(&a.image) => {}
                other
                    if index == 0
                        && djxl_reference(&path)
                            .and_then(|r| compare(&a.image, &r))
                            .is_some_and(|(worst, _)| worst <= djxl_tolerance(&a.image)) =>
                {
                    eprintln!("{name}: frame 0 matches libjxl (djxl), jxl-oxide differs ({other:?})");
                }
                Some((worst, _)) => problems.push(format!("{name}: frame {index} differs by {worst}")),
                None => problems.push(format!("{name}: shape of frame {index}")),
            }
        }
        checked += own.len();
    }
    for line in &problems {
        eprintln!("{line}");
    }
    assert!(problems.is_empty(), "{} problems", problems.len());
    assert!(checked > 0);
}
