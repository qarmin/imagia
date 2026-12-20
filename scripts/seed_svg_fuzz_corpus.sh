#!/usr/bin/env bash
# Seeds fuzz/svg_only/corpus/svg with the resvg test suite (clone: git clone https://github.com/linebender/resvg tmp/resvg-src).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
suite="${1:-$root/tmp/resvg-src/crates/resvg/tests/tests}"
out="$root/fuzz/svg_only/corpus/svg"
mkdir -p "$out"
count=0
while IFS= read -r -d '' f; do
    cp "$f" "$out/$(echo "${f#"$suite"/}" | tr '/' '_')"
    count=$((count + 1))
done < <(find "$suite" -name '*.svg' -size -200k -print0)
echo "seeded $count files into $out"
cp "$root"/scripts/svg_fuzz_seeds/*.svg "$out"/
echo "seeded the hand written files of scripts/svg_fuzz_seeds"
