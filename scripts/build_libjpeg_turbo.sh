#!/usr/bin/env bash
# libjpeg-turbo 3.x (12-bit and lossless cjpeg, absent from the distro package) into tmp/tools/ljt; make_corpus.py picks it up from there.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p tmp/tools
[ -d tmp/tools/ljt-src ] || git clone -q --depth 1 --branch 3.2.1 https://github.com/libjpeg-turbo/libjpeg-turbo tmp/tools/ljt-src
cmake -S tmp/tools/ljt-src -B tmp/tools/ljt-build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PWD/tmp/tools/ljt" >/dev/null
cmake --build tmp/tools/ljt-build -j"$(nproc)"
cmake --install tmp/tools/ljt-build >/dev/null
tmp/tools/ljt/bin/cjpeg -version
