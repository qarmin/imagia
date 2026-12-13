//! The code block of README.md is the one of `examples/readme.rs`, and the feature table the one of `src/lib.rs`; they must not drift apart.
#![allow(clippy::unwrap_used)]

use std::path::Path;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn readme_block_equals_the_compiled_example() {
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    let example = std::fs::read_to_string(root().join("examples/readme.rs")).unwrap();
    let (_, after) = readme.split_once("```rust\n").unwrap();
    let (block, _) = after.split_once("```\n").unwrap();
    let (_, body) = example.split_once("let icc_profile").unwrap();
    let body = body.split_once('\n').unwrap().1;
    let body: Vec<&str> = body
        .lines()
        .take_while(|l| l.trim() != "Ok(())")
        .map(|l| l.strip_prefix("    ").unwrap_or(l))
        .collect();
    assert_eq!(block.lines().collect::<Vec<_>>(), body);
}

#[test]
fn feature_table_equals_the_readme_table() {
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    let lib = std::fs::read_to_string(root().join("src/lib.rs")).unwrap();
    let table = |text: &str| -> Vec<String> {
        let after = text.split_once("| feature | what |").unwrap().1;
        after
            .lines()
            .skip(1)
            .map(|l| l.trim_start_matches("//! ").trim_end())
            .take_while(|l| l.starts_with('|'))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(table(&readme), table(&lib));
}
