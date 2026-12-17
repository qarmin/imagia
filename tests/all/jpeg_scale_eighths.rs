//! Scaled decoding by every M/8 against libjpeg-turbo's `djpeg -scale M/8` (only with `just external-tests`).
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{Decode, Scale};

fn pnm_samples(pnm: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while pnm[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !pnm[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(std::str::from_utf8(&pnm[start..at]).unwrap().to_owned());
    }
    (
        fields[1].parse().unwrap(),
        fields[2].parse().unwrap(),
        pnm[at + 1..].to_vec(),
    )
}

/// Files the own decoder does not read (odd sampling, 12 bit, arithmetic), and spectral selection scans, where djpeg smooths blocks.
fn is_own_8bit_huffman(name: &str) -> bool {
    ![
        "12bit",
        "16bit",
        "arith",
        "lossless",
        "hierarchical",
        "cmyk",
        "ycck",
        "sampling",
        "spectral",
    ]
    .iter()
    .any(|word| name.contains(word))
}

#[test]
fn every_eighth_equals_djpeg() {
    if !crate::external::enabled() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jpeg_scale_eighths");
    std::fs::create_dir_all(&out).unwrap();
    let mut checked = 0;
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".jpg") || !is_own_8bit_huffman(&name) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        for numerator in 1..=8 {
            let scale = Scale::from_numerator(numerator).unwrap();
            let target = out.join("ref.pnm");
            let status = crate::external::command("djpeg")
                .args(["-scale", &format!("{numerator}/8"), "-outfile"])
                .arg(&target)
                .arg(&path)
                .output()
                .unwrap();
            if !status.status.success() {
                continue;
            }
            let (w, h, expected) = pnm_samples(&std::fs::read(&target).unwrap());
            let Ok(image) = Decode::new(&bytes).scale(scale).run() else {
                panic!("{name} {numerator}/8 does not decode");
            };
            assert_eq!((image.width(), image.height()), (w, h), "{name} {numerator}/8 size");
            let ours = image.samples_u16().iter().map(|&s| s as u8).collect::<Vec<_>>();
            if ours != expected {
                failures.push(format!("{name} {numerator}/8"));
            }
            checked += 1;
        }
    }
    assert!(failures.is_empty(), "differs from djpeg: {failures:?}");
    assert!(checked > 100, "only {checked} comparisons");
}
