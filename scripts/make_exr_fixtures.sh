#!/usr/bin/env bash
# Writes tests/data/exr/<name>.exr (one per compression, plus tiled) and <name>.ref.exr, the same pixels after oiiotool
# decoded them and rewrote them with ZIP. Our decoder must give identical output for both (needs oiiotool).
set -euo pipefail
cd "$(dirname "$0")/.."
out=tests/data/exr
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
oiiotool --pattern noise:type=gaussian:mean=0.5:stddev=0.2 83x45 4 --ch 0,1,2,3 -o "$tmp/noise.exr" >/dev/null
oiiotool --pattern fill:topleft=0,0,0,1:topright=1,0,0,1:bottomleft=0,1,0,1:bottomright=1,1,1,1 83x45 4 \
    --add "$tmp/noise.exr" --mulc 0.5 -o "$tmp/src.exr"
for c in none rle zip zips piz pxr24 b44 b44a; do
    oiiotool "$tmp/src.exr" -d half --compression $c -o "$out/half-rgba-$c.exr"
    oiiotool "$out/half-rgba-$c.exr" -d half --compression zip -o "$out/half-rgba-$c.ref.exr"
done
for c in piz pxr24 zip; do
    oiiotool "$tmp/src.exr" -d float --compression $c -o "$out/float-rgba-$c.exr"
    oiiotool "$out/float-rgba-$c.exr" -d float --compression zip -o "$out/float-rgba-$c.ref.exr"
done
for c in piz pxr24 b44 zip; do
    oiiotool "$tmp/src.exr" --ch R,G,B -d half --tile 16 16 --compression $c -o "$out/half-rgb-tiled-$c.exr"
    oiiotool "$out/half-rgb-tiled-$c.exr" --ch R,G,B -d half --compression zip -o "$out/half-rgb-tiled-$c.ref.exr"
done
oiiotool "$tmp/src.exr" --ch R,G,B -d half --compression piz -o "$out/half-rgb-piz.exr"
oiiotool "$out/half-rgb-piz.exr" -d half --compression zip -o "$out/half-rgb-piz.ref.exr"
