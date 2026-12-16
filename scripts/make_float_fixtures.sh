#!/usr/bin/env bash
# The same half-float picture (tests/data/exr/half-rgba-zip.exr, with values above 1.0) written by oiiotool as PFM
# and TIFF (32-bit float); tests/all/float_images.rs checks that every reader returns the same floats.
set -euo pipefail
cd "$(dirname "$0")/.."
src=tests/data/exr/half-rgba-zip.exr
out=tests/data/float
oiiotool $src --ch R,G,B -o $out/rgb.pfm
oiiotool $src --ch R,G,B -d float --compression zip -o $out/rgb.tif
oiiotool $src --ch R,G,B,A -d float --compression lzw -o $out/rgba.tif
