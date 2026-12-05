#!/usr/bin/env bash
# Seeds fuzz/corpus/by_format: every corpus file gets the selector byte of its format directory (index into FORMATS in fuzz/fuzz_targets/by_format.rs).
set -euo pipefail
out=fuzz/corpus/by_format
mkdir -p "$out"
selector_for() {
    case "$1" in
        tests/corpus/jpeg-lossless/*) echo 1 ;;
        tests/corpus/jpeg-ls/*) echo 2 ;;
        tests/corpus/jpeg2000/*) echo 6 ;;
        tests/corpus/htj2k/*) echo 7 ;;
        tests/corpus/jpeg/*) echo 0 ;;
        tests/corpus/png/*) echo 3 ;;
        tests/corpus/tiff/*) echo 4 ;;
        tests/corpus/webp/*) echo 5 ;;
        tests/corpus/jxl/*) echo 8 ;;
        tests/corpus/exr/*) echo 9 ;;
        tests/corpus/gif/*) echo 10 ;;
        tests/corpus/bmp/*) echo 11 ;;
        *) echo 0 ;;
    esac
}
find tests/corpus -type f -not -name '*.tsv' | while read -r f; do
    sel=$(selector_for "$f")
    { printf "\\$(printf '%03o' "$sel")"; cat "$f"; } > "$out/$(basename "$f")"
done
