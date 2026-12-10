//! `Decode::partial` of OpenEXR files: a cut file keeps the chunks that were written, a zeroed offset table is rebuilt by scanning.
#![cfg(feature = "exr")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imgalifier::{Decode, Format};

fn table_range(bytes: &[u8]) -> Option<(usize, usize)> {
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version & 0x1800 != 0 {
        return None;
    }
    let mut at = 8;
    while bytes[at] != 0 {
        while bytes[at] != 0 {
            at += 1;
        }
        at += 1;
        while bytes[at] != 0 {
            at += 1;
        }
        at += 1;
        let size = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + size;
    }
    let start = at + 1;
    let first = u64::from_le_bytes(bytes[start..start + 8].try_into().unwrap()) as usize;
    (first > start && (first - start).is_multiple_of(8)).then_some((start, first))
}

fn corpus() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/exr");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "exr") {
            let bytes = std::fs::read(&path).unwrap();
            if Decode::new(&bytes).run().is_ok() {
                files.push((path.file_name().unwrap().to_string_lossy().to_string(), bytes));
            }
        }
    }
    files
}

#[test]
fn cut_files_keep_the_chunks_that_were_written() {
    let mut problems = Vec::new();
    let mut checked = 0;
    for (name, bytes) in corpus() {
        if table_range(&bytes).is_none() {
            continue;
        }
        let whole = Decode::new(&bytes).run().unwrap();
        let cut = &bytes[..bytes.len() * 3 / 4];
        let Ok(partial) = Decode::new(cut).format(Format::Exr).partial(true).run() else {
            problems.push(format!("{name}: partial decode failed"));
            continue;
        };
        checked += 1;
        assert_eq!((partial.width(), partial.height()), (whole.width(), whole.height()));
        let (a, b) = (whole.samples_u16(), partial.samples_u16());
        let equal = a.iter().zip(b.iter()).filter(|(x, y)| x == y).count();
        let few_blocks = ["piz", "dwa", "b44"].iter().any(|n| name.contains(n));
        if !few_blocks && equal * 5 < a.len() * 2 {
            problems.push(format!("{name}: only {equal} of {} samples kept", a.len()));
        }
        if !name.contains("mipmapped") && Decode::new(cut).format(Format::Exr).run().is_ok() {
            problems.push(format!("{name}: the strict decode accepted a cut file"));
        }
    }
    assert!(checked > 15, "only {checked} files checked");
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_zeroed_offset_table_is_rebuilt_by_scanning() {
    let mut problems = Vec::new();
    let mut checked = 0;
    for (name, mut bytes) in corpus() {
        let Some((start, end)) = table_range(&bytes) else {
            continue;
        };
        let whole = Decode::new(&bytes).run().unwrap();
        bytes[start..end].fill(0);
        if Decode::new(&bytes).run().is_ok() {
            problems.push(format!("{name}: the strict decode accepted a zeroed table"));
        }
        let Ok(partial) = Decode::new(&bytes).partial(true).run() else {
            problems.push(format!("{name}: partial decode failed"));
            continue;
        };
        checked += 1;
        if partial.samples_u16() != whole.samples_u16() {
            problems.push(format!("{name}: rebuilt table gives another picture"));
        }
    }
    assert!(checked > 15, "only {checked} files checked");
    assert!(problems.is_empty(), "{problems:#?}");
}
