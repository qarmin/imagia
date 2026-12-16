#!/usr/bin/env bash
# Seeds fuzz/corpus/by_format: every corpus file gets the selector byte of its format (the index among the enabled formats, see fuzz/fuzz_targets/by_format.rs and examples/format_selector.rs).
set -euo pipefail
out=fuzz/corpus/by_format
mkdir -p "$out"
cargo build --release -q --features common,professional,raw --example format_selector
selector=target/release/examples/format_selector
for dir in tests/corpus/*/; do
    name=$(basename "$dir")
    sel=$("$selector" "$name")
    find "$dir" -type f -not -name '*.tsv' | while read -r f; do
        { printf "\\$(printf '%03o' "$sel")"; cat "$f"; } > "$out/${name}_$(basename "$f")"
    done
done
