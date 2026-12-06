#!/usr/bin/env bash
# Builds libde265 and libheif (with HEVC decoding) from references/ into tmp/tools/prefix; heif-dec there is the HEIC reference decoder of scripts/compare_tree.py.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=$root/tmp/tools/prefix
build=$root/tmp/tools/src
mkdir -p "$prefix" "$build"
cmake -S "$root/references/libde265" -B "$build/de265" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DENABLE_SDL=OFF -DENABLE_ENCODER=OFF
cmake --build "$build/de265" -j "$(nproc)"
cmake --install "$build/de265"
PKG_CONFIG_PATH=$prefix/lib/pkgconfig cmake -S "$root/references/libheif" -B "$build/heif" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_PREFIX_PATH="$prefix" \
  -DWITH_LIBDE265=ON -DWITH_LIBDE265_PLUGIN=OFF -DWITH_X265=OFF -DWITH_AOM_DECODER=OFF -DWITH_AOM_ENCODER=OFF -DWITH_DAV1D=OFF -DWITH_RAV1E=OFF -DWITH_SvtEnc=OFF \
  -DWITH_OpenJPEG_DECODER=OFF -DWITH_OpenJPEG_ENCODER=OFF -DWITH_EXAMPLES=ON -DBUILD_TESTING=OFF -DWITH_GDK_PIXBUF=OFF
cmake --build "$build/heif" -j "$(nproc)"
cmake --install "$build/heif"
