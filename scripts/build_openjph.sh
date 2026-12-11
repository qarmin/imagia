#!/usr/bin/env bash
# Builds OpenJPH master (ojph_expand, ojph_compress) into tmp/tools/openjph-build; the packaged 0.26.0 decodes the
# HT significance propagation pass differently. Set OPENJPH_SRC to use an existing checkout instead of cloning.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
src="${OPENJPH_SRC:-$root/tmp/tools/openjph-src}"
[ -d "$src" ] || git clone --depth 1 https://github.com/aous72/OpenJPH "$src"
cmake -S "$src" -B "$root/tmp/tools/openjph-build" -DCMAKE_BUILD_TYPE=Release -DOJPH_BUILD_TESTS=OFF
cmake --build "$root/tmp/tools/openjph-build" -j"$(nproc)"
