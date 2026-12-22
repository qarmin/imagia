#!/usr/bin/env bash
# Every format of imagia-extras builds alone, without warnings.
set -uo pipefail
cd "$(dirname "$0")/.."

features=$(sed -n '/^\[features\]/,/^\[dependencies\]/p' imagia-extras/Cargo.toml | grep -E '^[a-z0-9_-]+ = ' | grep -v '^default' | cut -d' ' -f1)
failed=()
for f in $features; do
    echo "== ${f:-no features}"
    RUSTFLAGS="-D warnings" cargo check -p imagia-extras --lib --no-default-features ${f:+--features "$f"} || failed+=("${f:-none}")
done
if [ ${#failed[@]} -ne 0 ]; then
    printf 'FAIL: %s\n' "${failed[@]}"
    exit 1
fi
echo "extras features: OK"
