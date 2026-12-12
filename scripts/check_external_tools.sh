#!/usr/bin/env bash
# Lists the external programs the comparison tests need (`just external-tests`) and fails when one is missing.
set -uo pipefail
cd "$(dirname "$0")/.."
export PATH="$PWD/tmp/tools/ljt/bin:$PWD/tmp/tools/bin:$PATH"
tools="exiftool magick convert zstd opj_decompress oiiotool cjpeg djpeg jpegtran webpmux anim_dump heif-enc heif-dec avifenc avifgainmaputil tiffinfo tiffcp ffmpeg ffprobe djxl cjxl dcm2pnm ojph_compress python3"
missing=0
for tool in $tools; do
    command -v "$tool" > /dev/null || { echo "missing: $tool"; missing=1; }
done
openjph=tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand
[ -x "$openjph" ] || { echo "missing: $openjph (bash scripts/build_openjph.sh)"; missing=1; }
python3 -c "import PIL" 2> /dev/null || { echo "missing: python3 module PIL (Pillow)"; missing=1; }
exit $missing
