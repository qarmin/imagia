#!/usr/bin/env bash
# run_armv7_tests.sh <target dir> [regex]: runs the test binaries `just test-armv7` built under qemu-arm, every test in its own process; output of failed tests in tmp/test_out/armv7/
set -euo pipefail

readonly TARGET_DIR=${1:?target directory}
readonly FILTER=${2:-.}
readonly TEST_TIMEOUT=900
readonly OUT=$PWD/tmp/test_out/armv7

# shellcheck disable=SC2329 # called through xargs
run_one() {
    local binary=$1 name=$2
    local log="$OUT/${name//:/_}.txt"
    if timeout "$TEST_TIMEOUT" qemu-arm "$binary" --exact "$name" >"$log" 2>&1; then
        rm "$log"
    else
        echo "FAIL $name: $(grep -aE -A1 -m1 'panicked at|memory allocation' "$log" | tr '\n' ' ' || echo timeout)"
        return 1
    fi
}
export -f run_one
export OUT TEST_TIMEOUT

mkdir -p "$OUT"
failed=0
# the newest build of the unit tests (imagia-*) and of the integration tests (all-*)
for prefix in imagia all; do
    binary=$(find "$PWD/$TARGET_DIR" -path '*release-checked*' -name "$prefix-*" -type f -executable -printf '%T@ %p\n' | sort -rn | sed -n '1s/^[^ ]* //p')
    [[ -n $binary ]] || { echo "no $prefix test binary in $TARGET_DIR" >&2; exit 1; }
    tests=$(qemu-arm "$binary" --list 2>/dev/null | sed -n 's/: test$//p' | grep -E -- "$FILTER" || true)
    [[ -n $tests ]] || continue
    echo "$prefix: $(wc -l <<<"$tests") tests"
    xargs -d '\n' -P "$(nproc)" -I{} bash -c 'run_one "$@"' _ "$binary" {} <<<"$tests" || failed=1
done
exit "$failed"
