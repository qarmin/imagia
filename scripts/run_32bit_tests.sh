#!/usr/bin/env bash
# run_32bit_tests.sh <target dir> <emulator> [regex]: runs the test binaries `just test-armv7` (emulator qemu-arm) or
# `just test-i686` (emulator "", the kernel runs them itself) built, every test in its own process with a limit of
# $TEST_TIMEOUT seconds (default 900); output of failed tests in tmp/test_out/<name of the target dir>/
set -euo pipefail

readonly TARGET_DIR=${1:?target directory}
readonly EMULATOR=${2?emulator}
readonly FILTER=${3:-.}
readonly TEST_TIMEOUT=${TEST_TIMEOUT:-900}
OUT=$PWD/tmp/test_out/$(basename "$TARGET_DIR")
readonly OUT

# shellcheck disable=SC2329 # called through xargs
run_one() {
    local binary=$1 name=$2
    local log="$OUT/${name//:/_}.txt" status=0
    timeout "$TEST_TIMEOUT" ${EMULATOR:+"$EMULATOR"} "$binary" --exact "$name" >"$log" 2>&1 || status=$?
    if [[ $status -eq 0 ]]; then
        rm "$log"
    elif [[ $status -eq 124 ]]; then
        echo "FAIL $name: timeout after $TEST_TIMEOUT s"
        return 1
    else
        echo "FAIL $name: $(grep -aE -A1 -m1 'panicked at|memory allocation' "$log" | tr '\n' ' ')"
        return 1
    fi
}
export -f run_one
export OUT TEST_TIMEOUT EMULATOR

mkdir -p "$OUT"
failed=0
# the newest build of the unit tests (imagia-*) and of the integration tests (all-*)
for prefix in imagia all; do
    binary=$(find "$PWD/$TARGET_DIR" -path '*release-checked*' -name "$prefix-*" -type f -executable -printf '%T@ %p\n' | sort -rn | sed -n '1s/^[^ ]* //p')
    [[ -n $binary ]] || { echo "no $prefix test binary in $TARGET_DIR" >&2; exit 1; }
    tests=$(${EMULATOR:+"$EMULATOR"} "$binary" --list 2>/dev/null | sed -n 's/: test$//p' | grep -E -- "$FILTER" || true)
    [[ -n $tests ]] || continue
    echo "$prefix: $(wc -l <<<"$tests") tests"
    xargs -d '\n' -P "$(nproc)" -I{} bash -c 'run_one "$@"' _ "$binary" {} <<<"$tests" || failed=1
done
exit "$failed"
