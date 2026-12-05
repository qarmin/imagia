#!/usr/bin/env bash
# Builds the speed corpus of scripts/perf_own.sh in tmp/bench_corpus from one JPEG photo (default corpuss/photo_01.jpg); needs ImageMagick, cjxl, opj_compress and cjpeg.
set -euo pipefail
cd "$(dirname "$0")/.."
SRC=${1:-corpuss/photo_01.jpg}
C=tmp/bench_corpus
mkdir -p "$C"
convert "$SRC" "$C/src.png"
convert "$SRC" "$C/src.ppm"
cjxl "$C/src.png" "$C/ll_e3.jxl" -d 0 -e 3
cjxl "$C/src.png" "$C/ll_e7.jxl" -d 0 -e 7
cjxl "$C/src.png" "$C/vd_d1.jxl" -d 1 -e 5
cjxl "$C/src.png" "$C/mod_d1.jxl" -d 1 -m 1 -e 5
opj_compress -i "$C/src.ppm" -o "$C/ll.j2k"
opj_compress -i "$C/src.ppm" -o "$C/lossy.j2k" -I -r 10
opj_compress -i "$C/src.ppm" -o "$C/tiled.j2k" -t 1024,1024
cp "$SRC" "$C/photo.jpg"
cjpeg -progressive -quality 90 "$C/src.ppm" > "$C/prog.jpg"
cjpeg -quality 90 -restart 64 "$C/src.ppm" > "$C/rst.jpg"
