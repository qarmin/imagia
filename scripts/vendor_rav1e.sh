#!/usr/bin/env bash
# Vendors the Rust sources of rav1e (BSD-2-Clause, https://github.com/xiph/rav1e) and v_frame into vendor/rav1e (the AV1 encoder of feature `avif-encode`).
# Usage: scripts/vendor_rav1e.sh <rav1e source dir> <v_frame source dir>   (for example the unpacked crates rav1e-0.8.1 and v_frame-0.3.9)
# Copied: the encoder without assembly, C API, command line tools, tests and the crates av-scenechange, av1-grain, bitstream-io, rayon, log, profiling, itertools, num-*, aligned-vec, which are replaced by the small modules of patches/rav1e/shim/.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
rav1e="${1:?rav1e source dir}"
vframe="${2:?v_frame source dir}"
dst="$root/vendor/rav1e"
rm -rf "$dst"
mkdir -p "$dst/v_frame"

cp -r "$rav1e/src/." "$dst/"
cp -r "$vframe/src/." "$dst/v_frame/"
cp "$rav1e/LICENSE" "$dst/COPYING"
cp "$rav1e/PATENTS" "$dst/PATENTS"
printf 'rav1e %s, v_frame %s\n' "$(basename "$rav1e")" "$(basename "$vframe")" > "$dst/VENDORED_FROM"
rm -rf "$dst/x86" "$dst/arm" "$dst/asm" "$dst/bin" "$dst/ext" "$dst/capi.rs" "$dst/fuzzing.rs" "$dst/test_encode_decode" "$dst/api/test.rs"
rm "$dst/lib.rs"
cp "$root/patches/rav1e/mod.rs" "$dst/mod.rs"
cp "$root/patches/rav1e/cpu_features.rs" "$dst/cpu_features/mod.rs"
rm "$dst/cpu_features/rust.rs"
mv "$dst/v_frame/lib.rs" "$dst/v_frame/mod.rs"
cp -r "$root/patches/rav1e/shim/." "$dst/"

python3 -I "$root/scripts/vendor_rav1e.py" "$dst"

for patch in "$root"/patches/rav1e/*.patch; do
  git -C "$root" apply -p1 --directory=vendor/rav1e "$patch"
done
