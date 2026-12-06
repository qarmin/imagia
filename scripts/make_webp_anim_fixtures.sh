#!/bin/bash
# Animated WebP fixtures with every dispose/blend combination, lossy and lossless frames with alpha (needs cwebp, webpmux, python3 + Pillow).
set -euo pipefail
out="$(dirname "$0")/../tests/data/webp_anim"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
python3 -I - "$tmp" <<'P'
import sys, random
from PIL import Image
random.seed(5)
tmp = sys.argv[1]
for i, (w, h) in enumerate([(64, 48), (30, 20), (40, 36), (22, 18)]):
    im = Image.new("RGBA", (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            a = 255 if (x // 4 + y // 4 + i) % 3 else (60 + 40 * i)
            px[x, y] = ((x * 5 + i * 40) % 256, (y * 7 + i * 20) % 256, (x * y + i * 90) % 256, a)
    im.save(f"{tmp}/f{i}.png")
P
for kind in lossy lossless; do
    for i in 0 1 2 3; do
        if [ "$kind" = lossy ]; then cwebp -q 70 -alpha_q 80 "$tmp/f$i.png" -o "$tmp/$kind$i.webp" 2>/dev/null
        else cwebp -lossless "$tmp/f$i.png" -o "$tmp/$kind$i.webp" 2>/dev/null; fi
    done
    for dispose in 0 1; do
        for blend in b nb; do
            flag="+b"; [ "$blend" = nb ] && flag="-b"
            webpmux -frame "$tmp/${kind}0.webp" "+100+0+0+$dispose$flag" \
                    -frame "$tmp/${kind}1.webp" "+70+10+8+$dispose$flag" \
                    -frame "$tmp/${kind}2.webp" "+50+4+2+$dispose$flag" \
                    -frame "$tmp/${kind}3.webp" "+30+20+10+$dispose$flag" \
                    -loop 2 -o "$out/$kind-dispose$dispose-$blend.webp"
        done
    done
done
ls "$out"
