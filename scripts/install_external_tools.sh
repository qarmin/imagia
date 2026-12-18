#!/usr/bin/env bash
# Installs the external programs of the comparison tests on Debian or Ubuntu (apt, sudo) and builds the ones that
# are not packaged in the right version into tmp/tools: OpenJPH master, libjpeg-turbo 3 (prebuilt in the Nightly release when it has them) and ImageMagick 7 (`magick`).
set -euo pipefail
cd "$(dirname "$0")/.."
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    libimage-exiftool-perl imagemagick zstd libopenjp2-tools openjph-tools openimageio-tools libjpeg-turbo-progs webp libheif-examples libheif-plugin-x265 libheif-plugin-aomenc \
    libavif-bin libtiff-tools ffmpeg libjxl-tools dcmtk python3-pil cmake g++ git curl
# OpenJPH master, libjpeg-turbo 3 and zstd: the archive of the Nightly release (built by scripts/build_external_tools_portable.sh), else built here
fetch_portable_tools() {
    local archive=tmp/tools/imagia-external-tools-x86_64.tar.zst
    [ "$(uname -m)" = x86_64 ] || return 1
    mkdir -p tmp/tools/portable-x86_64
    curl -fsSL -o "$archive" https://github.com/qarmin/imagia/releases/download/Nightly/imagia-external-tools-x86_64.tar.zst || return 1
    tar -C tmp/tools/portable-x86_64 --zstd -xf "$archive" || return 1
    mkdir -p tmp/tools/openjph-build/src/apps/ojph_expand tmp/tools/ljt/bin
    ln -sf "$PWD/tmp/tools/portable-x86_64/bin/ojph_expand" tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand
    for tool in cjpeg djpeg jpegtran; do ln -sf "$PWD/tmp/tools/portable-x86_64/bin/$tool" "tmp/tools/ljt/bin/$tool"; done
}
if [ ! -x tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand ] || [ ! -x tmp/tools/ljt/bin/djpeg ]; then
    fetch_portable_tools || {
        echo "no prebuilt tools in the Nightly release, building them"
        [ -x tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand ] || bash scripts/build_openjph.sh
        [ -x tmp/tools/ljt/bin/djpeg ] || bash scripts/build_libjpeg_turbo.sh
    }
fi
if ! command -v magick > /dev/null; then
    mkdir -p tmp/tools/bin
    curl -fsSL -o tmp/tools/bin/magick.AppImage https://imagemagick.org/archive/binaries/magick
    chmod +x tmp/tools/bin/magick.AppImage
    printf '#!/bin/sh\nexec "%s/tmp/tools/bin/magick.AppImage" --appimage-extract-and-run "$@"\n' "$PWD" > tmp/tools/bin/magick
    chmod +x tmp/tools/bin/magick
fi
bash scripts/check_external_tools.sh
