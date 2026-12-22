#!/usr/bin/env bash
# Cheap coverage of feature combinations with cargo-hack (cargo install cargo-hack): every feature alone with and without
# the default `std`, and every pair of the light features (no vendored AV1/HEVC, SVG, DICOM or the groups); the internal switches are only built through the features that use them, library only.
set -uo pipefail
cd "$(dirname "$0")/.."

INTERNAL="fuzzing,slow-tests,pipeline,hevc,unci-compression,bitdepth_8,bitdepth_16"
HEAVY="avif,avif-encode,heif,svg,dicom-rs,dicom-object,raw,resize,jxl,common,professional,$INTERNAL"
mkdir -p tmp/logs

failed=()
run() {
    local name=$1
    shift
    echo "== $name"
    "$@" || failed+=("$name")
}

run "each feature, no std" cargo hack check --lib --keep-going --each-feature --exclude-no-default-features --exclude-features "std,$INTERNAL"
run "each feature, with std" cargo hack check --lib --keep-going --each-feature --features std
run "pairs of light features, no std" cargo hack check --lib --keep-going --feature-powerset --depth 2 --exclude-no-default-features --exclude-features "$HEAVY,std"
run "pairs of light features, std" cargo hack check --lib --keep-going --feature-powerset --depth 2 --features std --exclude-features "$HEAVY"

if [ ${#failed[@]} -ne 0 ]; then
    printf 'FAIL: %s\n' "${failed[@]}"
    exit 1
fi
echo "features: OK"
