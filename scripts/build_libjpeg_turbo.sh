#!/usr/bin/env bash
# libjpeg-turbo 3.x (12-bit and lossless cjpeg, absent from the distro package) into tmp/ljt; make_corpus.py picks it up from there.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p tmp
[ -d tmp/ljt-src ] || git clone -q --depth 1 --branch 3.2.1 https://github.com/libjpeg-turbo/libjpeg-turbo tmp/ljt-src
cmake -S tmp/ljt-src -B tmp/ljt-build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PWD/tmp/ljt" >/dev/null
cmake --build tmp/ljt-build -j"$(nproc)"
cmake --install tmp/ljt-build >/dev/null
tmp/ljt/bin/cjpeg -version
