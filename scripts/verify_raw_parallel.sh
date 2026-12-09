#!/bin/bash
# Runs scripts/verify_raw_libraw.py on every file below tmp/raw_samples, JOBS (default 12) files at a time, and writes
# the concatenated report to tmp/test_out/verify_raw_all.txt (one report per file in tmp/test_out/verify_raw/).
# Build the examples first: cargo build --release --features raw --example raw_inspect && cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
set -eu
cd "$(dirname "$0")/.."
jobs="${JOBS:-12}"
out=tmp/test_out/verify_raw
rm -rf "$out"
mkdir -p "$out"
find tmp/raw_samples -type f | sort | xargs -P "$jobs" -I{} bash -c \
    'f="$1"; python3 -I scripts/verify_raw_libraw.py "$f" > "$2/$(echo "$f" | tr / _).txt" 2>&1 || true' _ {} "$out"
cat "$out"/*.txt > tmp/test_out/verify_raw_all.txt
echo "identical or equal to the reference: $(grep -c "^\[ok\]" tmp/test_out/verify_raw_all.txt)"
grep '^\[FAIL\]' tmp/test_out/verify_raw_all.txt | sed 's/^/not identical: /' || true
