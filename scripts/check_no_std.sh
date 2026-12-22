#!/usr/bin/env bash
# Keeps the `no_std` build working: every no_std capable format alone and all of them together are checked without the
# `std` feature, on the host (the crate itself is `#![no_std]`, so a stray `std::` fails) and on aarch64-unknown-none
# (a target that has no `std` at all, so a dependency that needs it fails too; the x86_64 bare metal target cannot be
# used because it disables SSE, which the AVX2 kernels need). Features that need `std` must be refused at compile time.
set -uo pipefail
cd "$(dirname "$0")/.."

NO_STD_FEATURES="jpeg png gif webp tiff bmp ico tga qoi pnm hdr exr dds icns jpeg-lossless jpeg-ls jpeg2000 htj2k rle dpx psd metadata zstd"
NEEDS_STD_FEATURES="rayon catch-panics svg avif avif-encode heif jxl resize raw dicom-rs dicom-object proc"
BARE_TARGET=aarch64-unknown-none
all=$(echo "$NO_STD_FEATURES" | tr ' ' ',')

rustup target add "$BARE_TARGET" >/dev/null 2>&1 || true

failed=()
run() {
    local name=$1
    shift
    echo "== $name"
    "$@" || failed+=("$name")
}
refused() {
    local name=$1
    shift
    echo "== $name must be refused"
    if "$@" 2>/dev/null; then failed+=("$name was not refused"); fi
}

# the prelude import of a file is unused in a feature set that does not allocate there, so single features allow it
for f in $NO_STD_FEATURES; do
    RUSTFLAGS="-D warnings -A unused-imports" run "no_std: $f" cargo check --lib --no-default-features --features "alloc,$f"
done
RUSTFLAGS="-D warnings" run "no_std: all, host" cargo check --lib --no-default-features --features "alloc,$all"
RUSTFLAGS="-D warnings" run "no_std: all, $BARE_TARGET" cargo check --lib --target "$BARE_TARGET" --no-default-features --features "alloc,$all"
refused "no_std: png without std and without alloc" cargo check --lib --no-default-features --features png
for f in $NEEDS_STD_FEATURES; do
    refused "no_std: $f" cargo check --lib --no-default-features --features "alloc,$f"
done
if [ ${#failed[@]} -ne 0 ]; then
    printf 'FAIL: %s\n' "${failed[@]}"
    exit 1
fi
echo "no_std: OK"
