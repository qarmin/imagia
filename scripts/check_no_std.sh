#!/usr/bin/env bash
# Keeps the `no_std` build working: every no_std capable format alone and all of them together are checked without the
# `std` feature, on the host (the crate itself is `#![no_std]`, so a stray `std::` fails) and on aarch64-unknown-none
# (a target that has no `std` at all, so a dependency that needs it fails too; the x86_64 bare metal target cannot be
# used because it disables SSE, which the AVX2 kernels need) and on 32-bit x86, which has no kernels of its own.
# Format features imply `alloc` and the features that need `std` imply it, so no feature set may be refused; only a
# build with no feature at all is.
set -uo pipefail
cd "$(dirname "$0")/.."

NO_STD_FEATURES="jpeg png gif webp tiff bmp ico tga qoi pnm hdr exr dds jxl icns jpeg-lossless jpeg-ls jpeg2000 htj2k rle dpx psd heif metadata zstd"
BARE_TARGET=aarch64-unknown-none
X86_32_TARGET=i686-pc-windows-gnu
all=$(echo "$NO_STD_FEATURES" | tr ' ' ',')

rustup target add "$BARE_TARGET" "$X86_32_TARGET" >/dev/null 2>&1 || true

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
    RUSTFLAGS="-D warnings -A unused-imports" run "no_std: $f" cargo check --lib --no-default-features --features "$f"
done
RUSTFLAGS="-D warnings" run "no_std: all, host" cargo check --lib --no-default-features --features "$all"
for target in "$BARE_TARGET" "$X86_32_TARGET"; do
    RUSTFLAGS="-D warnings" run "no_std: all, $target" cargo check --lib --target "$target" --no-default-features --features "$all"
done
refused "no_std: no feature at all" cargo check --lib --no-default-features
if [ ${#failed[@]} -ne 0 ]; then
    printf 'FAIL: %s\n' "${failed[@]}"
    exit 1
fi
echo "no_std: OK"
