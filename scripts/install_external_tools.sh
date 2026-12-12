#!/usr/bin/env bash
# Installs the external programs of the comparison tests on Debian or Ubuntu (apt, sudo) and builds the ones that
# are not packaged in the right version into tmp/tools: OpenJPH master, libjpeg-turbo 3 and ImageMagick 7 (`magick`).
set -euo pipefail
cd "$(dirname "$0")/.."
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    libimage-exiftool-perl imagemagick zstd libopenjp2-tools openjph-tools openimageio-tools libjpeg-turbo-progs webp libheif-examples libheif-plugin-x265 libheif-plugin-aomenc \
    libavif-bin libtiff-tools ffmpeg libjxl-tools dcmtk python3-pil cmake g++ git curl
[ -x tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand ] || bash scripts/build_openjph.sh
[ -x tmp/tools/ljt/bin/djpeg ] || bash scripts/build_libjpeg_turbo.sh
if ! command -v magick > /dev/null; then
    mkdir -p tmp/tools/bin
    curl -fsSL -o tmp/tools/bin/magick.AppImage https://imagemagick.org/archive/binaries/magick
    chmod +x tmp/tools/bin/magick.AppImage
    printf '#!/bin/sh\nexec "%s/tmp/tools/bin/magick.AppImage" --appimage-extract-and-run "$@"\n' "$PWD" > tmp/tools/bin/magick
    chmod +x tmp/tools/bin/magick
fi
bash scripts/check_external_tools.sh
