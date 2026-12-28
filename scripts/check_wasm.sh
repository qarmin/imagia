#!/usr/bin/env bash
# Keeps the library working on WebAssembly: checks every format alone for `wasm32-unknown-unknown` with and without
# `std`, then runs `examples/corpus_digest.rs` built for `wasm32-unknown-unknown` and `wasm32-wasip1` under Node over
# the test files and compares the decoded pictures and the encoded files with those of the native build.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

FORMATS="jpeg png gif webp tiff bmp ico tga qoi pnm hdr exr dds jxl icns jpeg-lossless jpeg-ls jpeg2000 htj2k rle dpx psd heif metadata zstd"
STD_FORMATS="avif avif-encode svg raw resize proc dicom-object rayon catch-panics"
ALL=common,professional,raw,metadata,resize,proc
UNKNOWN=wasm32-unknown-unknown
WASI=wasm32-wasip1
OUT=tmp/test_out/wasm

rustup target add "$UNKNOWN" "$WASI" >/dev/null 2>&1 || true
mkdir -p "$OUT"
failed=()
run() {
    local name=$1
    shift
    echo "== $name"
    "$@" || failed+=("$name")
}
check() { cargo check --lib --target "$UNKNOWN" "$@"; }

for f in $FORMATS; do
    RUSTFLAGS="-D warnings -A unused-imports" run "no std: $f" check --no-default-features --features "$f"
done
RUSTFLAGS="-D warnings" run "no std: all" check --no-default-features --features "${FORMATS// /,}"
for f in $STD_FORMATS; do
    RUSTFLAGS="-D warnings -A unused-imports" run "std: $f" check --features "$f"
done
RUSTFLAGS="-D warnings" run "std: all" check --features "$ALL,dicom-object,catch-panics"

mapfile -t files < <(find tests scripts/svg_fuzz_seeds -type f -not -name '*.rs' -not -name '*.tsv' -not -name '*.txt' | sort)
example=corpus_digest
built=${CARGO_TARGET_DIR:-target}
native() { "$built"/release/examples/$example "${files[@]}" >"$OUT/native.txt"; }
# Node 22 crashes when a garbage collection starts inside a fast call of its WASI functions
in_node() {
    node --no-warnings --no-turbo-fast-api-calls scripts/check_wasm.mjs "$built/$1/release/examples/$example.wasm" \
        "${files[@]}" >"$OUT/$1.txt"
}
build() { cargo build --release --example "$example" --features "$ALL" "$@"; }
run "build: native" build
run "build: $UNKNOWN" build --target "$UNKNOWN"
run "build: $WASI" build --target "$WASI"
echo "== ${#files[@]} files"
native & jobs=("$!")
in_node "$UNKNOWN" & jobs+=("$!")
in_node "$WASI" & jobs+=("$!")
for job in "${jobs[@]}"; do wait "$job" || failed+=("a run of $example ended with an error"); done
for target in "$UNKNOWN" "$WASI"; do
    run "$target against native" python3 -I scripts/compare_digests.py "$OUT/native.txt" "$OUT/$target.txt"
done

if [ ${#failed[@]} -ne 0 ]; then
    printf 'FAIL: %s\n' "${failed[@]}"
    exit 1
fi
echo "wasm: OK"
