#!/usr/bin/env bash
# Writes tests/data/psd_oiio/magick_{layers,bitmap,indexed_trans}.psd with ImageMagick from corpuss/photo_01.jpg and prints the
# expected.txt lines (8-bit read of OpenImageIO, colour of fully transparent pixels set to 0); also tests/data/rla/imagia_*.pic
# (written by this crate, read back by oiiotool). Needs magick, oiiotool, Pillow; run from the repository root.
set -euo pipefail
photo=corpuss/photo_01.jpg
out=tests/data/psd_oiio
work=$(mktemp -d tmp/psd_fixtures.XXXXXX)
trap 'rm -rf "$work"' EXIT

magick $photo -resize 257x126! -alpha set "$work/base.png"
for spec in "1 33x98+100+50 +15+15" "2 63x100+200+300 +84+13" "3 61x102+300+400 +175+14"; do
    set -- $spec
    magick $photo -crop "$2" +repage -alpha set "$work/l$1.png"
done
magick "$work/base.png" \( "$work/l1.png" -set page +15+15 \) \( "$work/l2.png" -set page +84+13 \) \
    \( "$work/l3.png" -set page +175+14 \) psd:$out/magick_layers.psd
magick $photo -resize 320x240! -colorspace Gray -threshold 50% -type bilevel -depth 1 psd:$out/magick_bitmap.psd
magick $photo -resize 320x240! -colors 200 -type palette psd:"$work/indexed.psd"

python3 -I - "$work/indexed.psd" $out/magick_indexed_trans.psd <<'PY'
import struct, sys
d = open(sys.argv[1], "rb").read()
p = 30 + struct.unpack(">I", d[26:30])[0]
resources = struct.unpack(">I", d[p:p + 4])[0]
block = b"8BIM" + struct.pack(">H", 1047) + b"\0\0" + struct.pack(">IH", 2, 3)
open(sys.argv[2], "wb").write(d[:p] + struct.pack(">I", resources + len(block)) + d[p + 4:p + 4 + resources] + block + d[p + 4 + resources:])
PY

for name in magick_layers magick_bitmap magick_indexed_trans; do
    oiiotool -i:subimage=0 $out/$name.psd -d uint8 -o "$work/$name.png" 2>/dev/null
    python3 -I - "$work/$name.png" $name.psd <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGBA" if len(Image.open(sys.argv[1]).getbands()) == 4 else "RGB")
data = bytearray(im.tobytes())
step = len(im.getbands())
if step == 4:
    for i in range(0, len(data), 4):
        if data[i + 3] == 0:
            data[i:i + 3] = b"\0\0\0"
h = 0xcbf29ce484222325
for b in data:
    h = ((h ^ b) * 0x100000001b3) & (2**64 - 1)
print(sys.argv[2], im.width, im.height, step, "%016x" % h)
PY
done

magick $photo -resize 96x72! "$work/pic_rgb.png"
magick $photo -resize 97x71! -colors 6 +dither "$work/pic_flat.png"
for pair in "pic_rgb imagia_rgb" "pic_flat imagia_rgb_flat"; do
    set -- $pair
    cargo run -q --release --features softimage,png --example encode_to -- "$work/$1.png" softimage tests/data/rla/$2.pic
    oiiotool -i tests/data/rla/$2.pic -d uint8 -o "$work/$2.png"
    python3 -I - "$work/$2.png" tests/data/rla/$2.pic.u8 <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1])
open(sys.argv[2], "wb").write(f"{im.width} {im.height} {len(im.getbands())}\n".encode() + im.tobytes())
PY
done
