//! Every corpus file decoded with 1, 2 and 4 threads must give the same image (or fail for every count).
#![cfg(all(feature = "common", feature = "professional", feature = "raw"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imagia::Decode;

const MAX_FILE_BYTES: u64 = 4 << 20;

#[test]
fn corpus_decoding_does_not_depend_on_threads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let mut problems = Vec::new();
    let mut checked = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        let full = dir.join(path);
        let Ok(meta) = std::fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let bytes = std::fs::read(&full).unwrap();
        let single = Decode::new(&bytes).threads(1).run();
        for threads in [2, 4] {
            let multi = Decode::new(&bytes).threads(threads).run();
            match (&single, &multi) {
                (Ok(a), Ok(b)) if a == b => {}
                (Err(_), Err(_)) => {}
                (Ok(_), Ok(_)) => problems.push(format!("{path}: {threads} threads give other pixels")),
                (Ok(_), Err(e)) => problems.push(format!("{path}: {threads} threads fail ({e}), 1 thread works")),
                (Err(e), Ok(_)) => problems.push(format!("{path}: 1 thread fails ({e}), {threads} threads work")),
            }
        }
        checked += 1;
    }
    eprintln!("checked {checked} corpus files");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
