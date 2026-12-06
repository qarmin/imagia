//! The code block of README.md is the one compiled as a doc test (`doc/readme_example.md`); they must not drift apart.
#![allow(clippy::unwrap_used)]

fn lines(text: &str, start: &str, hidden: &str) -> Vec<String> {
    let (_, after) = text.split_once(start).unwrap();
    let (block, _) = after.split_once("```\n").unwrap();
    block
        .lines()
        .filter(|l| !l.starts_with(hidden))
        .map(str::to_owned)
        .collect()
}

#[test]
fn readme_block_equals_the_compiled_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let example = std::fs::read_to_string(root.join("doc/readme_example.md")).unwrap();
    assert_eq!(lines(&readme, "```rust\n", "\0"), lines(&example, "```no_run\n", "# "));
}

#[test]
fn feature_table_equals_the_readme_table() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let docs = std::fs::read_to_string(root.join("doc/features.md")).unwrap();
    let table = |text: &str| -> Vec<String> {
        let after = text.split_once("| feature | what |").unwrap().1;
        after
            .lines()
            .take_while(|l| l.starts_with('|'))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(table(&readme), table(&docs));
}
