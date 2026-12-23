#!/usr/bin/env bash
# Re-encodes corpus TIFFs with tiffcp into tests/data/tiff/<name>.tif; tests/all/tiff_variants.rs checks that each variant
# decodes to the same pixels as the corpus file named in `base` (needs tiffcp from libtiff-tools).
set -euo pipefail
cd "$(dirname "$0")/.."
src=tests/corpus/tiff/src00-64x48
out=tests/data/tiff
tiffcp -t -w 16 -l 16 -c lzw:2 $src-rgb-raw.tif $out/tiled-lzw-predictor.tif
tiffcp -t -w 32 -l 32 -c zip:2 $src-rgb16-lzw.tif $out/tiled-zip-predictor-16bit.tif
tiffcp -c zip:3 $src-gray-float32.tif $out/float-predictor.tif
tiffcp -c g3 $src-gray1bit-ccitt-g4.tif $out/g3-1d.tif
tiffcp -c g3:2d $src-gray1bit-ccitt-g4.tif $out/g3-2d.tif
tiffcp -c g3:2d:fill $src-gray1bit-ccitt-g4.tif $out/g3-2d-fill.tif
tiffcp -c g3:fill $src-gray1bit-ccitt-g4.tif $out/g3-1d-fill.tif
tiffcp -c g4 -r 5 $src-gray1bit-ccitt-g4.tif $out/g4-rows-per-strip-5.tif
tiffcp -c lzw -r 7 -p separate $src-rgb-raw.tif $out/planar-lzw-strips.tif
tiffcp -c packbits -B $src-rgb16-lzw.tif $out/big-endian-16bit-packbits.tif
tiffcp -c lzw:2 -B $src-rgb16-lzw.tif $out/big-endian-16bit-predictor.tif
tiffcp -c jpeg:r:50 -t -w 16 -l 16 $src-rgb-raw.tif $out/jpeg-tiled.tif
tiffcp -c lzw -f lsb2msb $src-gray-lzw.tif $out/fill-order-lsb.tif
tiffcp -c jpeg:r:90 -r 24 $src-rgb-raw.tif $out/jpeg-strips.tif
tiffcp -c lzma -r 48 $src-rgb-raw.tif $out/lzma-one-strip.tif
tiffcp -c jpeg:r:90 -r 48 $src-cmyk-lzw.tif $out/jpeg-cmyk-one-strip.tif
